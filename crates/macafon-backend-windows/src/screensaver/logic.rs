//! When each monitor goes black and wakes up, and which monitors play video; no Windows calls.
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    fn area(self) -> i64 {
        i64::from((self.right - self.left).max(0)) * i64::from((self.bottom - self.top).max(0))
    }
    fn overlap(self, other: Self) -> i64 {
        Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        }
        .area()
    }
    pub fn center(self) -> (i32, i32) {
        ((self.left + self.right) / 2, (self.top + self.bottom) / 2)
    }
    pub fn contains(self, (x, y): (i32, i32)) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
    pub fn covers(self, other: Self) -> bool {
        self.left <= other.left
            && self.top <= other.top
            && self.right >= other.right
            && self.bottom >= other.bottom
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Active {
    Idle,
    /// Started by hand: only input ends it.
    Manual,
}

#[derive(Debug, Clone)]
pub(super) struct MonitorState {
    pub id: String,
    pub rect: Rect,
    selected: bool,
    last_input: Instant,
    active: Option<Active>,
    /// Idle long enough, but media plays on it.
    pub media: bool,
}

impl MonitorState {
    pub fn active(&self) -> bool {
        self.active.is_some()
    }
    fn is_due(&self, timeout: Duration, now: Instant) -> bool {
        self.selected && now.saturating_duration_since(self.last_input) >= timeout
    }
}

/// Which monitors one burst of input belongs to.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Input {
    pub cursor: Option<usize>,
    pub cursor_moved: bool,
    pub foreground: Option<usize>,
}

/// Input right after a manual start is the click or shortcut that started it.
const MANUAL_GRACE: Duration = Duration::from_millis(1500);

#[derive(Default)]
pub(super) struct Engine {
    pub monitors: Vec<MonitorState>,
    grace_until: Option<Instant>,
}

impl Engine {
    /// Take the connected monitors; one that moved, resized or is new starts over.
    pub fn set_monitors(&mut self, monitors: Vec<(String, Rect, bool)>, now: Instant) {
        let old = std::mem::take(&mut self.monitors);
        self.monitors = monitors
            .into_iter()
            .map(|(id, rect, selected)| {
                let kept = old.iter().find(|m| m.id == id && m.rect == rect);
                MonitorState {
                    last_input: kept.map_or(now, |m| m.last_input),
                    active: kept.and_then(|m| m.active).filter(|_| selected),
                    media: selected && kept.is_some_and(|m| m.media),
                    id,
                    rect,
                    selected,
                }
            })
            .collect();
    }

    pub fn any_active(&self) -> bool {
        self.monitors.iter().any(MonitorState::active)
    }

    pub fn monitor_at(&self, point: (i32, i32)) -> Option<usize> {
        self.monitors.iter().position(|m| m.rect.contains(point))
    }

    /// The user did something: idle timers restart and the monitors in use wake up.
    pub fn input(&mut self, input: Input, per_monitor: bool, now: Instant) {
        if self.grace_until.is_some_and(|until| now < until) {
            return;
        }
        self.grace_until = None;
        for (index, monitor) in self.monitors.iter_mut().enumerate() {
            // Mouse movement belongs to the monitor under the cursor; keys, clicks and the wheel
            // to that one and to the focused window's.
            let used = !per_monitor
                || input.cursor == Some(index)
                || (!input.cursor_moved && input.foreground == Some(index));
            if used {
                monitor.last_input = now;
                monitor.active = None;
            }
        }
    }

    /// Whether some monitor is idle long enough for media to matter.
    pub fn due(&self, timeout: Duration, now: Instant) -> bool {
        self.monitors.iter().any(|m| m.is_due(timeout, now))
    }

    /// Start or stop by idle time and media. Without a timeout nothing starts by itself.
    pub fn step(&mut self, timeout: Option<Duration>, media: &[bool], now: Instant) {
        for (index, monitor) in self.monitors.iter_mut().enumerate() {
            let due = timeout.is_some_and(|timeout| monitor.is_due(timeout, now));
            monitor.media = due && media.get(index).copied().unwrap_or(false);
            if monitor.active != Some(Active::Manual) {
                monitor.active = (due && !monitor.media).then_some(Active::Idle);
            }
        }
    }

    pub fn start(&mut self, now: Instant) {
        for monitor in self.monitors.iter_mut().filter(|m| m.selected) {
            monitor.active = Some(Active::Manual);
            monitor.media = false;
        }
        self.grace_until = Some(now + MANUAL_GRACE);
    }

    /// Everything on, idle timers from zero (stopped by hand, or the system woke up).
    pub fn reset(&mut self, now: Instant) {
        self.grace_until = None;
        for monitor in &mut self.monitors {
            monitor.active = None;
            monitor.media = false;
            monitor.last_input = now;
        }
    }
}

/// A visible window of an application.
#[derive(Debug, Clone)]
pub(super) struct Window {
    /// Lowercase executable name, `firefox.exe`.
    pub exe: String,
    pub title: String,
    pub rect: Rect,
    /// Covers a whole monitor without being maximized: a full-screen video or a game.
    pub fullscreen: bool,
}

const BROWSERS: &[&str] = &[
    "chrome.exe",
    "chromium.exe",
    "msedge.exe",
    "firefox.exe",
    "librewolf.exe",
    "waterfox.exe",
    "zen.exe",
    "brave.exe",
    "opera.exe",
    "opera_gx.exe",
    "vivaldi.exe",
    "arc.exe",
    "thorium.exe",
    // Yandex Browser.
    "browser.exe",
];

/// Video players. Music players are left out on purpose: music is no reason to keep a panel lit.
const PLAYERS: &[&str] = &[
    "vlc.exe",
    "mpv.exe",
    "mpvnet.exe",
    "smplayer.exe",
    "potplayer.exe",
    "potplayermini.exe",
    "potplayermini64.exe",
    "wmplayer.exe",
    "video.ui.exe",
    "mpc-hc.exe",
    "mpc-hc64.exe",
    "mpc-be.exe",
    "mpc-be64.exe",
    "kodi.exe",
    "plex.exe",
    "jellyfinmediaplayer.exe",
    "embytheater.exe",
];

/// Lowercase parts of window titles of video sites and players.
const TITLES: &[&str] = &[
    "youtube",
    "twitch",
    "netflix",
    "hulu",
    "disney+",
    "prime video",
    "hbo max",
    "paramount+",
    "peacock",
    "crunchyroll",
    "vimeo",
    "dailymotion",
    "tiktok",
    "bilibili",
    "rutube",
    "vk video",
    "vk видео",
    "кинопоиск",
    "kinopoisk",
    "plex",
    "jellyfin",
    "emby",
    "media player",
    "picture in picture",
    "picture-in-picture",
    "картинка в картинке",
    // X: "Home / X".
    " / x",
];

/// Smaller windows are controls, not video.
const MIN_AREA: i64 = 10_000;

fn mark(monitors: &[Rect], window: Rect, out: &mut [bool]) {
    let area = window.area();
    for (monitor, out) in monitors.iter().zip(out) {
        // A window border a few pixels over the edge does not count.
        let overlap = monitor.overlap(window);
        *out |= overlap >= MIN_AREA && overlap * 10 >= area;
    }
}

/// The monitors to keep on while something holds the display awake. `audible` are the lowercase
/// executables heard now: Windows reports sound per process, and a browser plays from another
/// process of the same executable than the one that owns the window.
pub(super) fn media_monitors(
    monitors: &[Rect],
    windows: &[Window],
    audible: &[String],
    block_on_muted: bool,
) -> Vec<bool> {
    let mut out = vec![false; monitors.len()];
    if audible.is_empty() {
        out.fill(block_on_muted);
        return out;
    }
    let heard = |window: &&Window| audible.contains(&window.exe);
    for window in windows.iter().filter(heard) {
        let title = window.title.to_lowercase();
        if window.fullscreen
            || PLAYERS.contains(&window.exe.as_str())
            || TITLES.iter().any(|hint| title.contains(hint))
        {
            mark(monitors, window.rect, &mut out);
        }
    }
    if out.contains(&true) {
        return out;
    }
    if audible.iter().all(|exe| BROWSERS.contains(&exe.as_str())) {
        // A video site without a known title: it is in one of the browser's windows.
        for window in windows.iter().filter(heard) {
            mark(monitors, window.rect, &mut out);
        }
    } else {
        // An unknown application: never cover what it may be showing.
        out.fill(true);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: Rect = Rect {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    const RIGHT: Rect = Rect {
        left: 1920,
        top: 0,
        right: 3840,
        bottom: 1080,
    };
    const TIMEOUT: Duration = Duration::from_secs(60);

    fn engine(now: Instant) -> Engine {
        let mut engine = Engine::default();
        engine.set_monitors(
            vec![("left".into(), LEFT, true), ("right".into(), RIGHT, true)],
            now,
        );
        engine
    }
    fn active(engine: &Engine) -> Vec<bool> {
        engine.monitors.iter().map(MonitorState::active).collect()
    }

    #[test]
    fn global_input_starts_and_wakes_every_selected_monitor() {
        let start = Instant::now();
        let mut engine = engine(start);
        engine.set_monitors(
            vec![("left".into(), LEFT, true), ("right".into(), RIGHT, false)],
            start,
        );
        engine.step(Some(TIMEOUT), &[false, false], start + TIMEOUT / 2);
        assert_eq!(active(&engine), [false, false]);
        engine.step(Some(TIMEOUT), &[false, false], start + TIMEOUT);
        assert_eq!(active(&engine), [true, false]);
        engine.input(Input::default(), false, start + TIMEOUT);
        engine.step(Some(TIMEOUT), &[false, false], start + TIMEOUT);
        assert_eq!(active(&engine), [false, false]);
    }

    #[test]
    fn per_monitor_input_keeps_only_the_used_monitors_on() {
        let start = Instant::now();
        let mut engine = engine(start);
        let later = start + TIMEOUT;
        // The mouse moves on the left one; the focused window on the right does not count.
        let mouse = Input {
            cursor: Some(0),
            cursor_moved: true,
            foreground: Some(1),
        };
        engine.input(mouse, true, later);
        engine.step(Some(TIMEOUT), &[false, false], later);
        assert_eq!(active(&engine), [false, true]);
        // Typing into that window wakes it.
        let keys = Input {
            cursor_moved: false,
            ..mouse
        };
        engine.input(keys, true, later);
        engine.step(Some(TIMEOUT), &[false, false], later);
        assert_eq!(active(&engine), [false, false]);
    }

    #[test]
    fn media_holds_its_monitor_and_wakes_it_but_not_a_manual_start() {
        let start = Instant::now();
        let mut engine = engine(start);
        let later = start + TIMEOUT;
        engine.step(Some(TIMEOUT), &[true, false], later);
        assert_eq!(active(&engine), [false, true]);
        assert!(engine.monitors[0].media);
        engine.step(Some(TIMEOUT), &[false, true], later);
        assert_eq!(active(&engine), [true, false]);
        engine.start(later);
        engine.step(Some(TIMEOUT), &[true, true], later);
        assert_eq!(active(&engine), [true, true]);
        engine.input(Input::default(), false, later + MANUAL_GRACE / 2);
        assert_eq!(active(&engine), [true, true], "the starting click");
        engine.input(Input::default(), false, later + MANUAL_GRACE);
        assert_eq!(active(&engine), [false, false]);
    }

    #[test]
    fn layout_changes_and_wake_ups_start_over() {
        let start = Instant::now();
        let mut engine = engine(start);
        let later = start + TIMEOUT;
        engine.step(Some(TIMEOUT), &[], later);
        engine.set_monitors(
            vec![
                ("left".into(), LEFT, true),
                ("right".into(), Rect { top: 10, ..RIGHT }, true),
            ],
            later,
        );
        assert_eq!(active(&engine), [true, false]);
        engine.reset(later);
        engine.step(Some(TIMEOUT), &[], later + TIMEOUT / 2);
        assert_eq!(active(&engine), [false, false]);
        engine.step(Some(TIMEOUT), &[], later + TIMEOUT);
        assert_eq!(active(&engine), [true, true]);
        engine.step(None, &[], later + TIMEOUT);
        assert_eq!(active(&engine), [false, false], "the feature is off");
    }

    fn window(exe: &str, title: &str, monitor: Rect) -> Window {
        Window {
            exe: exe.into(),
            title: title.into(),
            rect: Rect {
                left: monitor.left + 100,
                right: monitor.right - 100,
                ..monitor
            },
            fullscreen: false,
        }
    }

    #[test]
    fn media_is_mapped_to_the_monitor_that_plays_it() {
        let map = |windows: &[Window], audible: &[&str], muted| {
            let audible: Vec<String> = audible.iter().map(|exe| (*exe).to_owned()).collect();
            media_monitors(&[LEFT, RIGHT], windows, &audible, muted)
        };
        let video = window("chrome.exe", "Cats - YouTube - Google Chrome", RIGHT);
        let mail = window("chrome.exe", "Inbox - Google Chrome", LEFT);
        let both = [video.clone(), mail.clone()];
        assert_eq!(map(&both, &["chrome.exe"], false), [false, true]);
        // An unknown site: the browser's own windows, not every monitor.
        assert_eq!(map(&[mail], &["chrome.exe"], false), [true, false]);
        // Muted.
        assert_eq!(map(&both, &[], false), [false, false]);
        assert_eq!(map(&both, &[], true), [true, true]);
        // A full-screen game; the music player next to it does not matter.
        let game = Window {
            fullscreen: true,
            rect: LEFT,
            ..window("game.exe", "Game", LEFT)
        };
        let music = window("spotify.exe", "Song", RIGHT);
        assert_eq!(
            map(&[game, music], &["game.exe", "spotify.exe"], false),
            [true, false]
        );
        // Unknown sound without a window to blame keeps everything on.
        assert_eq!(map(&[], &["app.exe"], false), [true, true]);
        // A window border over the edge does not count.
        let edge = Window {
            rect: Rect {
                left: 1900,
                ..RIGHT
            },
            ..window("vlc.exe", "", RIGHT)
        };
        assert_eq!(map(&[edge], &["vlc.exe"], false), [false, true]);
    }
}
