//! SoundDeck (PRD §7.6): a library of sound files the daemon plays into the virtual microphone
//! and the user's headphones at the same time.

use serde::{Deserialize, Serialize};

/// Largest decoded chunk of `sounddeck.upload`; its base64 stays under `MAX_LINE_BYTES`.
pub const SOUNDDECK_UPLOAD_CHUNK_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DownloaderInfo {
    pub available: bool,
    pub version: Option<String>,
    pub path: Option<String>,
    pub configured_path: Option<String>,
    pub ffmpeg: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum SoundDeckDownloadState {
    Queued,
    Downloading,
    Converting,
    Done,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SoundDeckDownload {
    pub id: String,
    pub url: String,
    pub title: Option<String>,
    pub category: Option<String>,
    pub state: SoundDeckDownloadState,
    pub progress_pct: Option<f32>,
    pub error: Option<String>,
    pub sound_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SoundDeckDownloadStarted {
    pub download_id: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum SoundDeckOverlayView {
    #[default]
    Grid,
    List,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum SoundDeckOverlayControls {
    #[default]
    Top,
    Bottom,
    Hidden,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SoundInfo {
    /// Path inside the library folder with `/` separators, `Memes/airhorn.mp3`; stable key for
    /// hotkeys (`sounddeck_play.<id>`) and per-sound settings.
    pub id: String,
    /// File name without extension.
    pub name: String,
    /// First-level subfolder; `null` for files in the folder itself.
    pub category: Option<String>,
    /// Known once the file was probed or decoded.
    pub duration_ms: Option<u32>,
    /// Per-sound volume, 0…200 %.
    pub volume_pct: f32,
    pub favorite: bool,
    /// Times played, for sorting like SoundDeck's play count.
    pub play_count: u32,
    /// The last start, Unix ms; `null` before the first one since Macafon records it.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub last_played_unix_ms: Option<u64>,
    /// When the file came into the library (its creation time), Unix ms; newest first is the
    /// default order.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub added_unix_ms: u64,
    /// The file could not be decoded.
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SoundDeckPlayback {
    pub sound_id: String,
    pub position_ms: u32,
    pub duration_ms: u32,
    pub paused: bool,
    pub looping: bool,
    /// Decoding: playback starts as soon as the sound is ready.
    pub loading: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SoundDeckPrefs {
    /// Play into Macafon Microphone, heard by the voice chat.
    pub to_microphone: bool,
    /// Play into the monitor device too, so the user hears the sound.
    pub to_headphones: bool,
    /// 0…200 %.
    pub microphone_volume_pct: f32,
    /// 0…200 %.
    pub headphones_volume_pct: f32,
    /// Silence the voice while a sound plays into the microphone.
    pub mute_voice_while_playing: bool,
    /// Monitor output device; `null` follows the system default output.
    pub monitor_device: Option<String>,
    /// Show the SoundDeck panel in the hotkey overlay.
    pub show_in_overlay: bool,
    #[serde(default)]
    pub overlay_view: SoundDeckOverlayView,
    #[serde(default)]
    pub overlay_controls: SoundDeckOverlayControls,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SoundDeckState {
    #[serde(default)]
    pub downloader: DownloaderInfo,
    #[serde(default)]
    pub downloads: Vec<SoundDeckDownload>,
    /// Absolute path of the library folder.
    pub folder: String,
    /// The folder is the default one (`Music\Macafon Sounds`), not picked by the user.
    pub default_folder: bool,
    /// Every first-level subfolder, including empty ones.
    pub categories: Vec<String>,
    pub sounds: Vec<SoundInfo>,
    #[serde(default)]
    pub problem_sounds: Vec<SoundInfo>,
    pub prefs: SoundDeckPrefs,
    pub playback: Option<SoundDeckPlayback>,
    /// Sounds reach Macafon Microphone (on Windows: VB-CABLE is installed).
    pub microphone_ready: bool,
}

/// `sounddeck.set_prefs`: absent fields stay; `monitor_device` has its own request.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SoundDeckPrefsPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_microphone: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_headphones: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub microphone_volume_pct: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headphones_volume_pct: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mute_voice_while_playing: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_in_overlay: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlay_view: Option<SoundDeckOverlayView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlay_controls: Option<SoundDeckOverlayControls>,
}

/// `sounddeck.set_sound`: absent fields stay.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SoundPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume_pct: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub favorite: Option<bool>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn download_requests_and_event_use_the_public_wire_names() {
        use crate::{Event, Request, RequestEnvelope};
        for (method, params) in [
            (
                "sounddeck.download",
                serde_json::json!({"url":"https://example.test/a", "category":null}),
            ),
            (
                "sounddeck.download_cancel",
                serde_json::json!({"download_id":"job-1"}),
            ),
            (
                "sounddeck.download_dismiss",
                serde_json::json!({"download_id":"job-1"}),
            ),
            (
                "sounddeck.set_downloader_path",
                serde_json::json!({"path":null}),
            ),
            ("sounddeck.check_downloader", serde_json::json!(null)),
        ] {
            let request = serde_json::json!({"id":1,"method":method,"params":params});
            let parsed: RequestEnvelope =
                serde_json::from_value(request).expect("download request");
            let encoded = serde_json::to_value(&parsed).expect("encode request");
            assert_eq!(encoded["method"], method);
            if matches!(parsed.request, Request::SoundDeckDownload { .. }) {
                assert_eq!(encoded["params"]["category"], serde_json::Value::Null);
            }
        }
        let job = SoundDeckDownload {
            id: "job-1".into(),
            url: "https://example.test/a".into(),
            title: None,
            category: None,
            state: SoundDeckDownloadState::Done,
            progress_pct: Some(100.0),
            error: None,
            sound_id: Some("a.wav".into()),
        };
        let event = Event::SoundDeckDownloads(vec![job]);
        let encoded = serde_json::to_value(&event).expect("download event");
        assert_eq!(encoded["event"], "sounddeck.downloads");
        assert_eq!(encoded["data"][0]["state"], "done");
        assert_eq!(
            serde_json::from_value::<Event>(encoded).expect("event round trip"),
            event
        );
    }

    #[test]
    fn old_sounddeck_preferences_default_to_grid_with_top_controls() {
        let prefs: SoundDeckPrefs = serde_json::from_value(serde_json::json!({
            "to_microphone": true, "to_headphones": true,
            "microphone_volume_pct": 100.0, "headphones_volume_pct": 70.0,
            "mute_voice_while_playing": false, "monitor_device": null,
            "show_in_overlay": true
        }))
        .expect("old preferences");
        assert_eq!(prefs.overlay_view, SoundDeckOverlayView::Grid);
        assert_eq!(prefs.overlay_controls, SoundDeckOverlayControls::Top);
    }
}
