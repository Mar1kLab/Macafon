//! Whether the user did something. Not `GetLastInputInfo`: any HID report restarts that timer,
//! and some USB sound cards send volume-key reports all the time, so it never gets idle.
//!
//! Raw input of an 8 kHz mouse would wake this process 8000 times a second, so the listener
//! hears only the first event after each look and then unsubscribes until the next one.
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{ERROR_SUCCESS, HWND};
use windows::Win32::UI::Input::XboxController::{
    XINPUT_GAMEPAD, XINPUT_GAMEPAD_LEFT_THUMB_DEADZONE, XINPUT_GAMEPAD_TRIGGER_THRESHOLD,
    XINPUT_STATE, XInputGetState,
};
use windows::Win32::UI::Input::{
    RAWINPUTDEVICE, RAWINPUTDEVICE_FLAGS, RIDEV_INPUTSINK, RIDEV_REMOVE, RegisterRawInputDevices,
};
use windows::Win32::UI::WindowsAndMessaging::{MSG, PM_REMOVE, PeekMessageW, WM_INPUT};

/// HID usage page and usage: mouse, keyboard, pen, touch screen, touchpad.
const DEVICES: [(u16, u16); 5] = [
    (0x01, 0x02),
    (0x01, 0x06),
    (0x0d, 0x02),
    (0x0d, 0x04),
    (0x0d, 0x05),
];
/// Asking for a missing gamepad is slow.
const GAMEPAD_SEARCH: Duration = Duration::from_secs(5);

pub(super) struct Listener {
    window: HWND,
    listening: bool,
    seen: bool,
    gamepads: [Option<Instant>; 4],
}

impl Listener {
    pub fn new(window: HWND) -> Self {
        Self {
            window,
            listening: false,
            seen: false,
            gamepads: [None; 4],
        }
    }

    pub fn listen(&mut self) {
        if !self.listening && !self.seen {
            self.listening = self.register(RIDEV_INPUTSINK, self.window);
        }
    }

    /// Unsubscribe and forget events that are already queued.
    pub fn stop(&mut self) {
        self.unsubscribe();
        self.seen = false;
        let mut message = MSG::default();
        // SAFETY: removes only raw input messages of this thread's own window.
        unsafe {
            while PeekMessageW(
                &mut message,
                Some(self.window),
                WM_INPUT,
                WM_INPUT,
                PM_REMOVE,
            )
            .as_bool()
            {}
        }
    }

    pub fn seen(&mut self) {
        self.seen = true;
        self.unsubscribe();
    }

    /// Input since the last call.
    pub fn take(&mut self) -> bool {
        std::mem::take(&mut self.seen) | self.gamepad_used()
    }

    fn unsubscribe(&mut self) {
        if self.listening {
            self.register(RIDEV_REMOVE, HWND::default());
            self.listening = false;
        }
    }

    fn register(&self, flags: RAWINPUTDEVICE_FLAGS, window: HWND) -> bool {
        let devices = DEVICES.map(|(page, usage)| RAWINPUTDEVICE {
            usUsagePage: page,
            usUsage: usage,
            dwFlags: flags,
            hwndTarget: window,
        });
        // SAFETY: the array lives through the call; the target window belongs to this thread.
        let result =
            unsafe { RegisterRawInputDevices(&devices, size_of::<RAWINPUTDEVICE>() as u32) };
        if let Err(error) = &result {
            tracing::warn!(%error, "The screen saver cannot watch input");
        }
        result.is_ok()
    }

    /// Gamepads stream reports even when they lie on the desk: only a pressed button, trigger
    /// or a stick outside its dead zone counts.
    fn gamepad_used(&mut self) -> bool {
        let mut used = false;
        for (index, missing_since) in self.gamepads.iter_mut().enumerate() {
            if missing_since.is_some_and(|at| at.elapsed() < GAMEPAD_SEARCH) {
                continue;
            }
            let mut state = XINPUT_STATE::default();
            // SAFETY: writes one XINPUT_STATE.
            if unsafe { XInputGetState(index as u32, &mut state) } == ERROR_SUCCESS.0 {
                *missing_since = None;
                used |= in_use(&state.Gamepad);
            } else {
                *missing_since = Some(Instant::now());
            }
        }
        used
    }
}

fn in_use(pad: &XINPUT_GAMEPAD) -> bool {
    let trigger = XINPUT_GAMEPAD_TRIGGER_THRESHOLD.0 as u8;
    // A worn stick rests farther out than the documented dead zone.
    let dead = XINPUT_GAMEPAD_LEFT_THUMB_DEADZONE.0 * 3 / 2;
    pad.wButtons.0 != 0
        || pad.bLeftTrigger > trigger
        || pad.bRightTrigger > trigger
        || [pad.sThumbLX, pad.sThumbLY, pad.sThumbRX, pad.sThumbRY]
            .into_iter()
            .any(|axis| i32::from(axis).abs() > i32::from(dead))
}
