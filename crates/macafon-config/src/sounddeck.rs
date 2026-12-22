//! `[sounddeck]`: the sound library and how it plays (PRD §7.6).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Per-sound and output volumes go up to twice the file's level.
pub const SOUNDDECK_MAX_VOLUME_PCT: f32 = 200.0;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundDeckOverlayView {
    #[default]
    Grid,
    List,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundDeckOverlayControls {
    #[default]
    Top,
    Bottom,
    Hidden,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SoundDeckConfig {
    /// Library folder; unset uses [`default_folder`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder: Option<PathBuf>,
    /// User's yt-dlp executable; unset searches PATH. The tool is never bundled.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub downloader_path: Option<PathBuf>,
    pub to_microphone: bool,
    pub to_headphones: bool,
    pub microphone_volume_pct: f32,
    pub headphones_volume_pct: f32,
    pub mute_voice_while_playing: bool,
    /// Monitor output device; unset follows the default output.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub monitor_device: Option<String>,
    pub show_in_overlay: bool,
    #[serde(default)]
    pub overlay_view: SoundDeckOverlayView,
    #[serde(default)]
    pub overlay_controls: SoundDeckOverlayControls,
    pub looping: bool,
    /// Output volumes are trims around the normalized level (owner request, 2026-10-18).
    /// Missing in older configs, whose volumes compensated for unnormalized sounds.
    #[serde(default)]
    pub normalized_levels: bool,
    /// `[sounddeck.sounds."Memes/airhorn.mp3"]`: only sounds with non-default settings.
    pub sounds: BTreeMap<String, SoundConfig>,
}

impl Default for SoundDeckConfig {
    fn default() -> Self {
        Self {
            folder: None,
            downloader_path: None,
            to_microphone: true,
            to_headphones: true,
            microphone_volume_pct: 100.0,
            headphones_volume_pct: 70.0,
            mute_voice_while_playing: false,
            monitor_device: None,
            show_in_overlay: true,
            overlay_view: SoundDeckOverlayView::default(),
            overlay_controls: SoundDeckOverlayControls::default(),
            looping: false,
            normalized_levels: true,
            sounds: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SoundConfig {
    pub volume_pct: f32,
    pub favorite: bool,
    pub play_count: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_played_unix_ms: Option<u64>,
}

impl Default for SoundConfig {
    fn default() -> Self {
        Self {
            volume_pct: 100.0,
            favorite: false,
            play_count: 0,
            last_played_unix_ms: None,
        }
    }
}

impl SoundConfig {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

impl SoundDeckConfig {
    pub fn folder(&self) -> PathBuf {
        self.folder.clone().unwrap_or_else(default_folder)
    }

    pub fn sound(&self, id: &str) -> SoundConfig {
        self.sounds.get(id).cloned().unwrap_or_default()
    }

    /// Change one sound's settings, dropping the entry once it is back to the defaults.
    pub fn edit_sound(&mut self, id: &str, edit: impl FnOnce(&mut SoundConfig)) {
        let mut sound = self.sound(id);
        edit(&mut sound);
        sound.volume_pct = clamp_volume(sound.volume_pct);
        if sound.is_default() {
            self.sounds.remove(id);
        } else {
            self.sounds.insert(id.to_owned(), sound);
        }
    }

    /// Once: volumes set before loudness normalization (a headphones level of 1 % that tamed a
    /// full-scale stream) go back to the defaults, which now mean "as loud as the reference".
    pub fn normalize_levels(&mut self) -> bool {
        if self.normalized_levels {
            return false;
        }
        let defaults = Self::default();
        self.microphone_volume_pct = defaults.microphone_volume_pct;
        self.headphones_volume_pct = defaults.headphones_volume_pct;
        self.normalized_levels = true;
        true
    }

    /// A sound was renamed or moved: its settings and hotkeys follow it.
    pub fn rename_sound(&mut self, from: &str, to: &str) {
        if let Some(sound) = self.sounds.remove(from) {
            self.sounds.insert(to.to_owned(), sound);
        }
    }
}

/// Out-of-range and non-finite volumes become the nearest valid one (100 % for NaN).
pub fn clamp_volume(volume_pct: f32) -> f32 {
    if volume_pct.is_finite() {
        volume_pct.clamp(0.0, SOUNDDECK_MAX_VOLUME_PCT)
    } else {
        100.0
    }
}

/// `Macafon Sounds` in the music directory (XDG user directory on Linux).
pub fn default_folder() -> PathBuf {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    #[cfg(windows)]
    let music = home.join("Music");
    #[cfg(not(windows))]
    let music = {
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .unwrap_or_else(|| home.join(".config"));
        std::fs::read_to_string(config.join("user-dirs.dirs"))
            .ok()
            .and_then(|contents| xdg_music_dir(&contents, &home))
            .unwrap_or_else(|| home.join("Music"))
    };
    music.join("Macafon Sounds")
}

/// Read the quoted XDG assignment without evaluating shell code or other variables.
#[cfg(not(windows))]
fn xdg_music_dir(contents: &str, home: &std::path::Path) -> Option<PathBuf> {
    for line in contents.lines() {
        let Some((key, value)) = line.trim().split_once('=') else {
            continue;
        };
        if key.trim() != "XDG_MUSIC_DIR" {
            continue;
        }
        let value = value.trim().strip_prefix('"')?.strip_suffix('"')?;
        if value == "$HOME" {
            return Some(home.to_path_buf());
        }
        let mut chars = value.chars();
        let mut decoded = String::new();
        let mut expand_home = false;
        while let Some(ch) = chars.next() {
            match ch {
                '\\' => match chars.next()? {
                    escaped @ ('"' | '\\' | '$' | '`') => decoded.push(escaped),
                    other => {
                        decoded.push('\\');
                        decoded.push(other);
                    }
                },
                '$' if decoded.is_empty() && value.starts_with("$HOME/") => {
                    for _ in 0..4 {
                        chars.next()?;
                    }
                    expand_home = true;
                }
                '$' | '`' | '"' => return None,
                other => decoded.push(other),
            }
        }
        let path = if expand_home {
            home.join(decoded.trim_start_matches('/'))
        } else {
            PathBuf::from(decoded)
        };
        return path.is_absolute().then_some(path);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(windows))]
    #[test]
    fn sounddeck_xdg_music_parser() {
        let home = std::path::Path::new("/home/listener");
        for (value, expected) in [
            (
                r#"# ignored
XDG_DOWNLOAD_DIR="$HOME/Downloads"
XDG_MUSIC_DIR="$HOME/My Music""#,
                Some("/home/listener/My Music"),
            ),
            (r#"XDG_MUSIC_DIR="/media/Music""#, Some("/media/Music")),
            (r#"XDG_MUSIC_DIR="$HOME""#, Some("/home/listener")),
            (r#"XDG_MUSIC_DIR="/media/\$Music""#, Some("/media/$Music")),
            (r#"XDG_MUSIC_DIR="relative""#, None),
            (r#"XDG_MUSIC_DIR="$OTHER/Music""#, None),
            (r#"XDG_MUSIC_DIR="$(touch /tmp/unsafe)""#, None),
            (r#"XDG_MUSIC_DIR=unquoted"#, None),
            ("", None),
        ] {
            assert_eq!(
                xdg_music_dir(value, home),
                expected.map(PathBuf::from),
                "{value}"
            );
        }
    }

    #[test]
    fn sound_settings_drop_defaults_and_follow_renames() {
        let mut config = SoundDeckConfig::default();
        config.edit_sound("a.mp3", |sound| sound.volume_pct = 500.0);
        assert_eq!(config.sound("a.mp3").volume_pct, SOUNDDECK_MAX_VOLUME_PCT);
        config.rename_sound("a.mp3", "Memes/b.mp3");
        assert_eq!(config.sound("Memes/b.mp3").volume_pct, 200.0);
        config.edit_sound("Memes/b.mp3", |sound| sound.volume_pct = 100.0);
        assert!(config.sounds.is_empty());
    }

    #[test]
    fn levels_from_before_normalization_reset_once() {
        let mut old: SoundDeckConfig = toml::from_str(
            "headphones_volume_pct = 1.0
microphone_volume_pct = 40.0
",
        )
        .expect("old sounddeck section");
        assert!(
            old.downloader_path.is_none(),
            "old configs discover yt-dlp on PATH"
        );
        assert!(old.normalize_levels());
        assert_eq!(old.headphones_volume_pct, 70.0);
        assert_eq!(old.microphone_volume_pct, 100.0);
        old.headphones_volume_pct = 5.0;
        assert!(!old.normalize_levels());
        assert_eq!(old.headphones_volume_pct, 5.0);
        assert!(!SoundDeckConfig::default().normalize_levels());
    }

    #[test]
    fn custom_downloader_path_round_trips_without_a_config_migration() {
        let config = SoundDeckConfig {
            downloader_path: Some(PathBuf::from("Tools with spaces/yt-dlp.exe")),
            ..Default::default()
        };
        let encoded = toml::to_string(&config).expect("serialize downloader setting");
        let decoded: SoundDeckConfig = toml::from_str(&encoded).expect("read downloader setting");
        assert_eq!(decoded.downloader_path, config.downloader_path);
        assert!(
            !toml::to_string(&SoundDeckConfig::default())
                .expect("default config")
                .contains("downloader_path")
        );
    }
}
