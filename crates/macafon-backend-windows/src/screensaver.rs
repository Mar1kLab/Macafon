//! OLED screen saver (PRD §8.7): black windows over idle monitors, one thread with a timer.
//! Nothing is installed or hooked: input, media and windows are looked at once per check.
mod input;
mod logic;
mod media;

use crate::displays::DisplayError;
use logic::{Engine, Input, Rect};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BLACK_BRUSH, EnumDisplayMonitors, GetStockObject, HBRUSH, HDC, HMONITOR,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification, WTSUnRegisterSessionNotification,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, w};

/// The tracing target of the troubleshooting log, written only while `Settings::debug` is on.
pub const LOG: &str = "oled_screensaver";

#[derive(Debug, Clone, PartialEq)]
pub struct Monitor {
    /// The device path (`DisplayIdentity::path`).
    pub id: String,
    /// Desktop position of the top-left corner.
    pub x: i32,
    pub y: i32,
    pub selected: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// Start by itself after `idle_timeout`; a manual start works either way.
    pub enabled: bool,
    pub idle_timeout: Duration,
    pub check_interval: Duration,
    /// Extra pixels on each side, for panels that shift the picture.
    pub pixel_shift_px: i32,
    pub detect_media: bool,
    pub per_monitor_media: bool,
    pub block_on_muted: bool,
    pub per_monitor_input: bool,
    pub debug: bool,
    pub monitors: Vec<Monitor>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonitorStatus {
    pub id: String,
    pub active: bool,
    /// Idle long enough, but media plays on it.
    pub media: bool,
}

enum Command {
    Configure(Settings),
    Start,
    Stop,
}

/// Runs until dropped; every black window goes with it.
pub struct Screensaver {
    window: usize,
    commands: mpsc::Sender<Command>,
    thread: Option<std::thread::JoinHandle<()>>,
}

const TIMER: usize = 1;
const COMMAND: u32 = WM_APP + 1;
/// While a monitor is black, input is noticed at once, whatever the check interval.
const ACTIVE_INTERVAL: Duration = Duration::from_millis(100);
/// Notifications may open above the black window.
const TOPMOST_INTERVAL: Duration = Duration::from_secs(2);
/// A tick this late means the computer slept.
const SLEPT: Duration = Duration::from_secs(60);
const CLASS: PCWSTR = w!("MacafonScreensaver");
const BLACK_CLASS: PCWSTR = w!("MacafonScreensaverBlack");

impl Screensaver {
    pub fn spawn(
        settings: Settings,
        on_change: impl Fn(Vec<MonitorStatus>) + Send + 'static,
    ) -> Result<Self, DisplayError> {
        let (commands, receiver) = mpsc::channel();
        let (ready, started) = mpsc::sync_channel(1);
        let thread = std::thread::Builder::new()
            .name("macafon-screensaver".into())
            .spawn(move || run(settings, receiver, Box::new(on_change), ready))
            .map_err(|e| DisplayError::Rejected(format!("cannot start the screen saver: {e}")))?;
        match started.recv() {
            Ok(Ok(window)) => Ok(Self {
                window,
                commands,
                thread: Some(thread),
            }),
            Ok(Err(error)) => {
                let _ = thread.join();
                Err(error.into())
            }
            Err(_) => Err(DisplayError::Rejected(
                "the screen saver stopped during startup".into(),
            )),
        }
    }

    pub fn configure(&self, settings: Settings) {
        self.send(Command::Configure(settings));
    }

    /// Turn the selected monitors black now, until there is input.
    pub fn start(&self) {
        self.send(Command::Start);
    }

    pub fn stop(&self) {
        self.send(Command::Stop);
    }

    fn send(&self, command: Command) {
        if self.commands.send(command).is_ok() {
            self.post(COMMAND);
        }
    }

    fn post(&self, message: u32) {
        // SAFETY: an asynchronous message to this object's own window.
        let _ = unsafe {
            PostMessageW(
                Some(HWND(self.window as *mut _)),
                message,
                WPARAM(0),
                LPARAM(0),
            )
        };
    }
}

impl Drop for Screensaver {
    fn drop(&mut self) {
        self.post(WM_CLOSE);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Saver {
    window: HWND,
    commands: mpsc::Receiver<Command>,
    settings: Settings,
    engine: Engine,
    media: media::Media,
    windows: HashMap<String, HWND>,
    on_change: Box<dyn Fn(Vec<MonitorStatus>)>,
    reported: Vec<MonitorStatus>,
    input: input::Listener,
    seen_cursor: POINT,
    ticked_at: Instant,
    topmost_at: Instant,
}

thread_local! {
    static SAVER: RefCell<Option<Saver>> = const { RefCell::new(None) };
}

fn run(
    settings: Settings,
    commands: mpsc::Receiver<Command>,
    on_change: Box<dyn Fn(Vec<MonitorStatus>)>,
    ready: mpsc::SyncSender<windows::core::Result<usize>>,
) {
    // Audio sessions are COM objects; without COM the media scan finds no sound.
    let _com = crate::ComGuard::new();
    let window = match create_window() {
        Ok(window) => window,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    let now = Instant::now();
    let mut saver = Saver {
        window,
        commands,
        settings: settings.clone(),
        engine: Engine::default(),
        media: Default::default(),
        windows: HashMap::new(),
        on_change,
        reported: Vec::new(),
        input: input::Listener::new(window),
        seen_cursor: cursor(),
        ticked_at: now,
        topmost_at: now,
    };
    saver.configure(settings);
    SAVER.with(|slot| *slot.borrow_mut() = Some(saver));
    if ready.send(Ok(window.0 as usize)).is_err() {
        // Its WM_DESTROY ends the loop below.
        close(window);
    }
    let mut message = MSG::default();
    // SAFETY: the standard loop of this thread's windows.
    unsafe {
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            DispatchMessageW(&message);
        }
    }
    SAVER.with(|slot| {
        if let Some(mut saver) = slot.borrow_mut().take() {
            saver.input.stop();
            saver.close_all();
        }
    });
}

fn create_window() -> windows::core::Result<HWND> {
    // SAFETY: this thread registers its classes and owns the window. A class that a previous
    // saver of this process registered is the same one, so that failure is harmless.
    unsafe {
        // Physical pixels everywhere: window frames, the cursor, monitor bounds.
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance.into(),
            lpszClassName: CLASS,
            ..Default::default()
        });
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(black_procedure),
            hInstance: instance.into(),
            lpszClassName: BLACK_CLASS,
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            ..Default::default()
        });
        // Top-level: message-only windows get no power broadcasts.
        let window = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            CLASS,
            w!("Macafon screen saver"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        if let Err(error) = WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION) {
            tracing::debug!(%error, "The screen saver cannot watch the lock screen");
        }
        Ok(window)
    }
}

/// A message sent while the saver already works on this thread is skipped, not nested.
fn with_saver(action: impl FnOnce(&mut Saver)) {
    SAVER.with(|slot| {
        if let Ok(mut slot) = slot.try_borrow_mut()
            && let Some(saver) = slot.as_mut()
        {
            action(saver);
        }
    });
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_TIMER => with_saver(Saver::tick),
        COMMAND => with_saver(Saver::handle_commands),
        WM_POWERBROADCAST => {
            if matches!(
                wparam.0 as u32,
                PBT_APMRESUMESUSPEND | PBT_APMRESUMEAUTOMATIC
            ) {
                with_saver(Saver::woke_up);
            }
            return LRESULT(1);
        }
        WM_INPUT => {
            with_saver(Saver::input_seen);
            // SAFETY: the default procedure releases the raw input data.
            return unsafe { DefWindowProcW(window, message, wparam, lparam) };
        }
        // Input on the lock screen is not delivered here: unlocking counts as coming back.
        WM_WTSSESSION_CHANGE => {
            if wparam.0 as u32 == WTS_SESSION_UNLOCK {
                with_saver(Saver::woke_up);
            }
        }
        WM_DESTROY => {
            // SAFETY: undoes the registration of `create_window`.
            let _ = unsafe { WTSUnRegisterSessionNotification(window) };
            // SAFETY: ends only this thread's message loop.
            unsafe { PostQuitMessage(0) };
        }
        // SAFETY: untouched parameters go to the default procedure.
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}

unsafe extern "system" fn black_procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_SETCURSOR => {
            // SAFETY: hides the cursor only while it is over this window.
            unsafe { SetCursor(None) };
            LRESULT(1)
        }
        // The waking click must not reach or activate anything.
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATEANDEAT as isize),
        // SAFETY: untouched parameters go to the default procedure.
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

impl Saver {
    fn log(&self, line: std::fmt::Arguments) {
        if self.settings.debug {
            tracing::info!(target: LOG, "{line}");
        }
    }

    fn configure(&mut self, settings: Settings) {
        self.settings = settings;
        self.media.invalidate();
        let bounds = monitor_bounds();
        let monitors = self
            .settings
            .monitors
            .iter()
            .filter_map(|monitor| {
                let rect = bounds
                    .iter()
                    .find(|rect| (rect.left, rect.top) == (monitor.x, monitor.y))?;
                Some((monitor.id.clone(), *rect, monitor.selected))
            })
            .collect();
        self.engine.set_monitors(monitors, Instant::now());
        self.log(format_args!("Configured: {:?}", self.settings));
        // The bounds or the pixel shift may differ: draw the black windows anew.
        self.close_all();
        self.apply();
    }

    fn handle_commands(&mut self) {
        // The timer may have been off until now; that was not sleep.
        self.ticked_at = Instant::now();
        while let Ok(command) = self.commands.try_recv() {
            match command {
                Command::Configure(settings) => self.configure(settings),
                Command::Start => {
                    self.log(format_args!("Started by hand"));
                    self.engine.start(Instant::now());
                    self.apply();
                }
                Command::Stop => {
                    self.log(format_args!("Stopped by hand"));
                    self.engine.reset(Instant::now());
                    self.apply();
                }
            }
        }
    }

    /// After sleep the audio and power state is stale, and the user has just come back.
    fn woke_up(&mut self) {
        self.log(format_args!("The system woke up"));
        self.media.invalidate();
        let now = Instant::now();
        self.ticked_at = now;
        self.engine.reset(now);
        self.apply();
    }

    fn tick(&mut self) {
        let now = Instant::now();
        if now.saturating_duration_since(self.ticked_at) > SLEPT {
            // Modern Standby does not always send the resume broadcast.
            self.woke_up();
        }
        self.ticked_at = now;
        if let Some(input) = self.new_input() {
            self.engine
                .input(input, self.settings.per_monitor_input, now);
        }
        let timeout = self.settings.enabled.then_some(self.settings.idle_timeout);
        let media = if self.settings.detect_media
            && timeout.is_some_and(|timeout| self.engine.due(timeout, now))
        {
            let bounds: Vec<Rect> = self.engine.monitors.iter().map(|m| m.rect).collect();
            let options = media::Options {
                per_monitor: self.settings.per_monitor_media,
                block_on_muted: self.settings.block_on_muted,
                debug: self.settings.debug,
            };
            self.media.scan(&bounds, &options, now)
        } else {
            Vec::new()
        };
        self.engine.step(timeout, &media, now);
        self.apply();
    }

    fn input_seen(&mut self) {
        self.input.seen();
        if self.engine.any_active() {
            self.tick();
        }
    }

    /// Input since the last look, and where it happened.
    fn new_input(&mut self) -> Option<Input> {
        let fresh = self.input.take();
        let position = cursor();
        let moved = position != self.seen_cursor;
        self.seen_cursor = position;
        if !fresh {
            return None;
        }
        let foreground = foreground()
            .and_then(media::frame)
            .and_then(|rect| self.engine.monitor_at(rect.center()));
        Some(Input {
            cursor: self.engine.monitor_at((position.x, position.y)),
            cursor_moved: moved,
            foreground,
        })
    }

    /// Make the windows, the timer and the reported status match the engine.
    fn apply(&mut self) {
        let wanted: Vec<(String, Rect)> = self
            .engine
            .monitors
            .iter()
            .filter(|m| m.active())
            .map(|m| (m.id.clone(), m.rect))
            .collect();
        let gone: Vec<String> = self
            .windows
            .keys()
            .filter(|id| !wanted.iter().any(|(wanted, _)| wanted == *id))
            .cloned()
            .collect();
        for id in gone {
            if let Some(window) = self.windows.remove(&id) {
                self.log(format_args!("On again: {id}"));
                close(window);
            }
        }
        if wanted.iter().any(|(id, _)| !self.windows.contains_key(id)) {
            self.close_shell_popup(&wanted);
        }
        for (id, rect) in wanted {
            if self.windows.contains_key(&id) {
                continue;
            }
            match self.black(rect) {
                Ok(window) => {
                    self.log(format_args!("Black: {id} {rect:?}"));
                    self.windows.insert(id, window);
                    self.topmost_at = Instant::now();
                }
                Err(error) => tracing::warn!(%error, "Cannot cover a monitor"),
            }
        }
        self.keep_on_top();
        self.schedule();
        let status: Vec<MonitorStatus> = self
            .engine
            .monitors
            .iter()
            .map(|m| MonitorStatus {
                id: m.id.clone(),
                active: m.active(),
                media: m.media,
            })
            .collect();
        if status != self.reported {
            self.reported.clone_from(&status);
            (self.on_change)(status);
        }
    }

    fn keep_on_top(&mut self) {
        if self.windows.is_empty() || self.topmost_at.elapsed() < TOPMOST_INTERVAL {
            return;
        }
        self.topmost_at = Instant::now();
        for window in self.windows.values() {
            // SAFETY: only restacks this thread's own window.
            let _ = unsafe {
                SetWindowPos(
                    *window,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                )
            };
        }
    }

    fn schedule(&mut self) {
        let interval = if self.engine.any_active() {
            Some(ACTIVE_INTERVAL)
        } else {
            self.settings
                .enabled
                .then_some(self.settings.check_interval)
        };
        // SAFETY: replaces or stops the timer of this thread's own window.
        unsafe {
            match interval {
                Some(interval) => {
                    self.input.listen();
                    SetTimer(Some(self.window), TIMER, interval.as_millis() as u32, None);
                }
                None => {
                    // Nothing to time and nobody to wake: zero cost until the next command.
                    self.input.stop();
                    let _ = KillTimer(Some(self.window), TIMER);
                }
            }
        }
    }

    fn black(&self, rect: Rect) -> windows::core::Result<HWND> {
        let pad = self.settings.pixel_shift_px;
        // SAFETY: the class was registered by this process; this thread owns the new window.
        unsafe {
            let window = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                BLACK_CLASS,
                w!(""),
                WS_POPUP,
                rect.left - pad,
                rect.top - pad,
                rect.right - rect.left + pad * 2,
                rect.bottom - rect.top + pad * 2,
                None,
                None,
                Some(GetModuleHandleW(None)?.into()),
                None,
            )?;
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            Ok(window)
        }
    }

    fn close_all(&mut self) {
        for (_, window) in self.windows.drain() {
            close(window);
        }
    }

    /// The Start menu, search and the notification center draw above every window; Escape closes
    /// them. The key is ours, so it is not counted as input.
    fn close_shell_popup(&mut self, wanted: &[(String, Rect)]) {
        for _ in 0..2 {
            let covered = foreground()
                .filter(|window| is_shell_popup(*window))
                .and_then(media::frame)
                .is_some_and(|r| wanted.iter().any(|(_, rect)| rect.contains(r.center())));
            if !covered {
                return;
            }
            self.log(format_args!("Closing an open system menu"));
            let key = |flags| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VK_ESCAPE,
                        dwFlags: flags,
                        ..Default::default()
                    },
                },
            };
            self.input.stop();
            // SAFETY: two well-formed keyboard events.
            unsafe {
                SendInput(
                    &[key(Default::default()), key(KEYEVENTF_KEYUP)],
                    size_of::<INPUT>() as i32,
                );
            }
            std::thread::sleep(Duration::from_millis(250));
            self.input.listen();
        }
    }
}

fn close(window: HWND) {
    // SAFETY: only the thread that created a window calls this for it.
    let _ = unsafe { DestroyWindow(window) };
}

fn foreground() -> Option<HWND> {
    // SAFETY: reads a window handle; callers only query it.
    let window = unsafe { GetForegroundWindow() };
    (!window.is_invalid()).then_some(window)
}

fn is_shell_popup(window: HWND) -> bool {
    match media::window_exe(window).as_deref() {
        Some(
            "shellexperiencehost.exe"
            | "searchhost.exe"
            | "startmenuexperiencehost.exe"
            | "shellhost.exe",
        ) => true,
        Some("explorer.exe") => {
            // Task View; Explorer's folders and the desktop have other classes.
            let mut class = [0u16; 128];
            // SAFETY: writes at most the buffer length.
            let length = unsafe { GetClassNameW(window, &mut class) }.max(0) as usize;
            let class = String::from_utf16_lossy(&class[..length]);
            class.contains("XamlExplorerHostIslandWindow")
                || class.contains("Windows.UI.Core.CoreWindow")
        }
        _ => false,
    }
}

fn cursor() -> POINT {
    let mut point = POINT::default();
    // SAFETY: writes one POINT; it fails on a locked desktop and leaves the default.
    let _ = unsafe { GetCursorPos(&mut point) };
    point
}

fn monitor_bounds() -> Vec<Rect> {
    unsafe extern "system" fn collect(_: HMONITOR, _: HDC, rect: *mut RECT, data: LPARAM) -> BOOL {
        // SAFETY: Windows passes a valid RECT; `data` is the vector of the synchronous caller.
        unsafe { (*(data.0 as *mut Vec<Rect>)).push((*rect).into()) };
        true.into()
    }
    let mut bounds: Vec<Rect> = Vec::new();
    // SAFETY: synchronous enumeration into a vector that outlives it.
    let _ =
        unsafe { EnumDisplayMonitors(None, None, Some(collect), LPARAM(&raw mut bounds as isize)) };
    bounds
}
