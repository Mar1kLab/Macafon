//! OLED screen saver (PRD §8.7): black windows over idle monitors, against burn-in. Where the
//! platform has it (`Capabilities::screensaver`).

use crate::DisplayIdentity;
use serde::{Deserialize, Serialize};

pub const SCREENSAVER_IDLE_TIMEOUT_S: std::ops::RangeInclusive<u32> = 5..=3600;
pub const SCREENSAVER_CHECK_INTERVAL_MS: std::ops::RangeInclusive<u32> = 250..=10_000;
pub const SCREENSAVER_MAX_PIXEL_SHIFT_PX: u32 = 64;

/// The settings; which monitors it covers is chosen with `screensaver.set_monitor`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(default)]
pub struct ScreensaverPrefs {
    /// Start by itself on idle monitors; `screensaver.start` works either way.
    pub enabled: bool,
    pub idle_timeout_s: u32,
    /// A playing video or game keeps its monitor on.
    pub detect_media: bool,
    /// Off: media on any monitor keeps every monitor on.
    pub per_monitor_media: bool,
    /// Media that keeps the display on without sound counts too.
    pub block_on_muted: bool,
    /// On: each monitor has its own idle time; input wakes only the monitor it happens on.
    pub per_monitor_input: bool,
    pub check_interval_ms: u32,
    /// The black window is this much larger on each side, for panels that shift the picture.
    pub pixel_shift_px: u32,
    /// Write the troubleshooting log (`ScreensaverState::log_path`).
    pub debug_log: bool,
}

impl Default for ScreensaverPrefs {
    fn default() -> Self {
        Self {
            enabled: false,
            idle_timeout_s: 300,
            detect_media: true,
            per_monitor_media: true,
            block_on_muted: false,
            per_monitor_input: false,
            check_interval_ms: 1000,
            pixel_shift_px: 0,
            debug_log: false,
        }
    }
}

impl ScreensaverPrefs {
    /// Out-of-range numbers become the nearest valid ones.
    pub fn clamp(&mut self) {
        self.idle_timeout_s = self.idle_timeout_s.clamp(
            *SCREENSAVER_IDLE_TIMEOUT_S.start(),
            *SCREENSAVER_IDLE_TIMEOUT_S.end(),
        );
        self.check_interval_ms = self.check_interval_ms.clamp(
            *SCREENSAVER_CHECK_INTERVAL_MS.start(),
            *SCREENSAVER_CHECK_INTERVAL_MS.end(),
        );
        self.pixel_shift_px = self.pixel_shift_px.min(SCREENSAVER_MAX_PIXEL_SHIFT_PX);
    }

    pub fn apply(&mut self, patch: ScreensaverPatch) {
        fn set<T>(target: &mut T, value: Option<T>) {
            if let Some(value) = value {
                *target = value;
            }
        }
        set(&mut self.enabled, patch.enabled);
        set(&mut self.idle_timeout_s, patch.idle_timeout_s);
        set(&mut self.detect_media, patch.detect_media);
        set(&mut self.per_monitor_media, patch.per_monitor_media);
        set(&mut self.block_on_muted, patch.block_on_muted);
        set(&mut self.per_monitor_input, patch.per_monitor_input);
        set(&mut self.check_interval_ms, patch.check_interval_ms);
        set(&mut self.pixel_shift_px, patch.pixel_shift_px);
        set(&mut self.debug_log, patch.debug_log);
        self.clamp();
    }
}

/// `screensaver.set`: absent fields stay.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ScreensaverPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idle_timeout_s: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detect_media: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub per_monitor_media: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_on_muted: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub per_monitor_input: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_interval_ms: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pixel_shift_px: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub debug_log: Option<bool>,
}

/// A monitor that shows its own part of the desktop now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ScreensaverMonitor {
    pub identity: DisplayIdentity,
    pub name: String,
    /// The screen saver covers it; a monitor it has not seen before is selected.
    pub selected: bool,
    /// Black now.
    pub active: bool,
    /// Idle long enough, but media plays on it.
    pub media: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ScreensaverState {
    pub prefs: ScreensaverPrefs,
    pub monitors: Vec<ScreensaverMonitor>,
    /// Where `ScreensaverPrefs::debug_log` writes.
    pub log_path: String,
}
