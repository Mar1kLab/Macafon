//! What plays now: the system's "keep the display on" state, audible sessions, windows.
use super::logic::{Rect, Window, media_monitors};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows::Win32::System::Power::{
    CallNtPowerInformation, ES_DISPLAY_REQUIRED, SystemExecutionState,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::BOOL;

/// A scan is heavier than a timer tick.
const CACHE: Duration = Duration::from_secs(2);
/// Quiet passages of a film do not end it.
const SILENCE_GRACE: Duration = Duration::from_secs(30);
/// Sessions of paused players stay active with digital silence.
const AUDIBLE_PEAK: f32 = 0.0001;

#[derive(Default)]
pub(super) struct Media {
    scanned: Option<(Instant, Vec<bool>)>,
    heard_at: Option<Instant>,
}

pub(super) struct Options {
    pub per_monitor: bool,
    pub block_on_muted: bool,
    pub debug: bool,
}

impl Media {
    pub fn invalidate(&mut self) {
        *self = Self::default();
    }

    pub fn scan(&mut self, monitors: &[Rect], options: &Options, now: Instant) -> Vec<bool> {
        if let Some((at, result)) = &self.scanned
            && now.saturating_duration_since(*at) < CACHE
            && result.len() == monitors.len()
        {
            return result.clone();
        }
        let previous = self.scanned.take().map(|(_, result)| result);
        let result = self.look(monitors, options, previous.as_deref(), now);
        if options.debug && previous.as_ref() != Some(&result) {
            tracing::info!(target: super::LOG, monitors = ?result, "Media on monitors");
        }
        self.scanned = Some((now, result.clone()));
        result
    }

    fn look(
        &mut self,
        monitors: &[Rect],
        options: &Options,
        previous: Option<&[bool]>,
        now: Instant,
    ) -> Vec<bool> {
        if !display_required() {
            self.heard_at = None;
            return vec![false; monitors.len()];
        }
        let audible = audible();
        if !audible.is_empty() {
            self.heard_at = Some(now);
        } else if let Some(previous) = previous
            && previous.len() == monitors.len()
            && self
                .heard_at
                .is_some_and(|at| now.saturating_duration_since(at) < SILENCE_GRACE)
        {
            return previous.to_vec();
        }
        if !options.per_monitor {
            return vec![options.block_on_muted || !audible.is_empty(); monitors.len()];
        }
        if options.debug && previous.is_none_or(|previous| !previous.contains(&true)) {
            tracing::info!(target: super::LOG, ?audible, "The display is held awake");
        }
        media_monitors(
            monitors,
            &windows(monitors),
            &audible,
            options.block_on_muted,
        )
    }
}

/// Some process asked Windows to keep the display on, as players and browsers do with video.
pub(super) fn display_required() -> bool {
    let mut state = 0u32;
    // SAFETY: SystemExecutionState writes one ULONG into the buffer of exactly that size.
    let status = unsafe {
        CallNtPowerInformation(
            SystemExecutionState,
            None,
            0,
            Some((&raw mut state).cast()),
            size_of::<u32>() as u32,
        )
    };
    status.is_ok() && state & ES_DISPLAY_REQUIRED.0 != 0
}

fn exe_name(path: &str) -> String {
    path.rsplit('\\').next().unwrap_or(path).to_lowercase()
}

/// Lowercase executables with sound on any output, except Macafon's own.
fn audible() -> Vec<String> {
    let sessions = match crate::sessions::sessions() {
        Ok(sessions) => sessions,
        Err(error) => {
            tracing::debug!(%error, "Cannot read audio sessions for the screen saver");
            return Vec::new();
        }
    };
    let mut names: Vec<String> = sessions
        .into_iter()
        .filter(|s| {
            s.active && !s.system_sounds && !s.muted && s.volume > 0.0 && s.peak > AUDIBLE_PEAK
        })
        .filter_map(|s| s.executable.as_deref().map(exe_name))
        .filter(|name| !name.starts_with("macafon"))
        .collect();
    names.sort();
    names.dedup();
    names
}

impl From<RECT> for Rect {
    fn from(r: RECT) -> Self {
        Self {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        }
    }
}

struct Listing<'a> {
    monitors: &'a [Rect],
    windows: Vec<Window>,
}

fn windows(monitors: &[Rect]) -> Vec<Window> {
    let mut listing = Listing {
        monitors,
        windows: Vec::new(),
    };
    // SAFETY: EnumWindows is synchronous; the callback gets the listing that outlives the call.
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&raw mut listing as isize)) };
    listing.windows
}

unsafe extern "system" fn collect(window: HWND, data: LPARAM) -> BOOL {
    // SAFETY: `data` is the live listing of `windows`, used by this synchronous callback only.
    let listing = unsafe { &mut *(data.0 as *mut Listing) };
    // SAFETY: read-only queries of a window handle; a window closed meanwhile only fails them.
    unsafe {
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        );
        if !IsWindowVisible(window).as_bool()
            || IsIconic(window).as_bool()
            || cloaked != 0
            || GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0
        {
            return true.into();
        }
        let (Some(rect), Some(exe)) = (frame(window), window_exe(window)) else {
            return true.into();
        };
        let mut title = [0u16; 512];
        let length = GetWindowTextW(window, &mut title).max(0) as usize;
        listing.windows.push(Window {
            exe,
            title: String::from_utf16_lossy(&title[..length]),
            rect,
            fullscreen: !IsZoomed(window).as_bool()
                && listing.monitors.iter().any(|monitor| rect.covers(*monitor)),
        });
    }
    true.into()
}

/// The visible frame, without the invisible resize borders.
pub(super) fn frame(window: HWND) -> Option<Rect> {
    let mut rect = RECT::default();
    // SAFETY: both calls write one RECT for a window handle that may already be gone.
    unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut rect).cast(),
            size_of::<RECT>() as u32,
        )
        .or_else(|_| GetWindowRect(window, &mut rect))
        .ok()?;
    }
    Some(rect.into())
}

/// Lowercase executable name of the window's process.
pub(super) fn window_exe(window: HWND) -> Option<String> {
    let mut process = 0;
    // SAFETY: reads the owner of a window handle; a stale handle yields 0.
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    crate::sessions::executable(process).map(|path| exe_name(&path))
}
