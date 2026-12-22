//! Command-line syntax, independent of transport and output.

use clap::{Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

#[derive(Parser)]
#[command(version, about = "Open Macafon, or control the daemon with `ctl`")]
pub(super) struct Cli {
    /// Without a command, open the Macafon window.
    #[command(subcommand)]
    pub(super) command: Option<Top>,
}

#[derive(Subcommand)]
pub(super) enum Top {
    /// Run the daemon next to this binary (or on PATH), forwarding all following arguments.
    #[command(disable_help_flag = true)]
    Daemon {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<std::ffi::OsString>,
    },
    /// Restore the previous system microphone and output, including without a running daemon.
    RestoreDefault,
    /// Open the quick panel with every volume and the microphone switches, or close it.
    QuickPanel {
        /// Open the compact tray panel instead of the centered hotkey overlay.
        #[arg(long)]
        tray: bool,
    },
    /// Send a command to the running macafond.
    Ctl {
        /// Print raw JSON replies.
        #[arg(long, global = true)]
        json: bool,
        #[command(subcommand)]
        command: Ctl,
    },
}

#[derive(Subcommand)]
pub(super) enum Ctl {
    /// List and switch saved monitor layouts (Windows).
    Display {
        #[command(subcommand)]
        command: Option<DisplayCommand>,
    },
    /// OLED screen saver (Windows): turn it on or off, or cover the selected monitors now.
    Screensaver {
        #[arg(value_enum)]
        action: Option<ScreensaverAction>,
    },
    /// Enable or disable local dictation.
    Dictation {
        #[arg(value_enum, default_value_t = Switch::Toggle)]
        state: Switch,
    },
    /// Show the microphone state.
    Status,
    /// Stop the daemon; the virtual microphone disappears.
    Quit,
    /// Start the daemon with the desktop session; shows the state without an argument.
    Autostart {
        #[arg(value_enum)]
        state: Option<Switch>,
    },
    /// List presets, or manage user presets.
    Presets {
        #[command(subcommand)]
        command: Option<PresetsCommand>,
    },
    /// Load a preset by id, or `next` / `previous` (keeps mute and bypass).
    Preset { id: String },
    /// Microphone commands as written in desktop shortcuts: `ctl mic mute toggle` (HK-004).
    Mic {
        #[command(subcommand)]
        command: MicCommand,
    },
    /// List hotkeys, or bind one: `ctl hotkeys set mic_mute_toggle Ctrl+Alt+M` (`none` clears).
    Hotkeys {
        #[command(subcommand)]
        command: Option<HotkeysCommand>,
    },
    /// Mute the virtual microphone (digital silence).
    Mute {
        #[arg(value_enum, default_value_t = Switch::Toggle)]
        state: Switch,
    },
    /// Bypass all processing.
    Bypass {
        #[arg(value_enum)]
        state: Switch,
    },
    /// List physical microphones.
    Devices,
    /// Make Macafon the system microphone; requires explicit --confirm.
    SetDefault {
        #[arg(long)]
        confirm: bool,
    },
    /// Restore the previous system microphone.
    RestoreDefault,
    /// Select the physical microphone by node.name; `none` disconnects.
    Device { name: String },
    /// Choose the physical input channel; mix combines stereo input.
    InputChannel {
        #[arg(value_enum)]
        channel: Channel,
    },
    /// Select the fallback microphone by node.name; `none` disables fallback.
    FallbackDevice { name: String },
    /// Set the input gain in dB.
    Gain {
        #[arg(allow_hyphen_values = true)]
        gain_db: f32,
    },
    /// Measure silence, then speech, and tune Gain, High-pass, NS and Expander.
    Calibrate,
    /// A/B test: record the raw microphone, loop it raw (A) or processed (B).
    Ab {
        #[command(subcommand)]
        command: AbCommand,
    },
    /// Show the mixer, or turn it on/off (CH-009).
    Mixer {
        #[arg(value_enum)]
        state: Option<Switch>,
    },
    /// Change one output channel by id (main, voice, music, …); for desktop hotkeys (HK-004).
    Channel {
        id: String,
        #[command(subcommand)]
        action: ChannelAction,
    },
    /// List applications, or move one to a channel (APP-004).
    Apps {
        #[command(subcommand)]
        command: Option<AppsCommand>,
    },
    /// Play the channels into this output (node.name); `default` follows the previous system
    /// default (OUT-001, OUT-003).
    Output { name: String },
    /// List the SoundDeck's sounds, or play and stop them; for desktop hotkeys (HK-004).
    // `soundpad` is the name before 0.9.0, kept for existing desktop shortcuts.
    #[command(name = "sounddeck", alias = "soundpad")]
    SoundDeck {
        #[command(subcommand)]
        command: Option<SoundDeckCommand>,
    },
    /// Run the self-checks (§9.6) and print them.
    Doctor,
    /// Print meter frames (dBFS) as JSON lines.
    Meters {
        #[arg(long, default_value_t = 30)]
        hz: u32,
        /// Stop after this many frames.
        #[arg(long)]
        count: Option<usize>,
    },
}

#[derive(Subcommand)]
pub(super) enum MicCommand {
    Mute {
        #[arg(value_enum, default_value_t = Switch::Toggle)]
        state: Switch,
    },
    Bypass {
        #[arg(value_enum, default_value_t = Switch::Toggle)]
        state: Switch,
    },
    Preset {
        id: String,
    },
}

#[derive(Subcommand)]
pub(super) enum HotkeysCommand {
    List,
    Set {
        action: String,
        shortcut: String,
        #[arg(long)]
        secondary: bool,
    },
}

#[derive(Subcommand)]
pub(super) enum ChannelAction {
    /// `+5` / `-5` change by percent points; `40` sets 40%.
    Volume {
        #[arg(allow_hyphen_values = true)]
        value: String,
    },
    Mute {
        #[arg(value_enum, default_value_t = Switch::Toggle)]
        state: Switch,
    },
    /// Make it the channel new apps start in (CH-003).
    Default,
}

#[derive(Subcommand)]
pub(super) enum SoundDeckCommand {
    List,
    /// Play a sound by id, `Memes/airhorn.mp3`.
    Play {
        id: String,
    },
    /// Play a random sound, of one category if given.
    Random {
        category: Option<String>,
    },
    Stop,
    /// Pause or resume.
    Pause,
}

#[derive(Subcommand)]
pub(super) enum AppsCommand {
    List,
    /// Move every stream of the app now and remember it.
    Move {
        key: String,
        channel: String,
    },
}

#[derive(Subcommand)]
pub(super) enum PresetsCommand {
    List,
    /// Save the current chain as a new preset.
    Save {
        name: String,
    },
    /// Overwrite a user preset with the current chain.
    Update {
        id: String,
    },
    Rename {
        id: String,
        name: String,
    },
    Duplicate {
        id: String,
    },
    Delete {
        id: String,
    },
    /// Write a .macafon-preset.json document (stdout without a file).
    Export {
        id: String,
        file: Option<PathBuf>,
    },
    /// Add a preset from a .macafon-preset.json file.
    Import {
        file: PathBuf,
    },
}

#[derive(Subcommand)]
pub(super) enum AbCommand {
    /// List playback devices and speaker warnings.
    Outputs,
    /// Export raw A or processed B as a mono float WAV (never overwrites).
    Export {
        #[arg(value_enum)]
        side: Side,
        file: PathBuf,
    },
    /// Show the A/B state.
    Status,
    /// Record the raw microphone and wait until done.
    Record {
        #[arg(long, default_value_t = 10)]
        seconds: u32,
    },
    /// Loop the clip into a sink node.name, or the default output.
    Play {
        #[arg(long)]
        device: Option<String>,
    },
    Stop,
    /// Listen to A (raw) or B (processed); toggles without an argument.
    Select {
        #[arg(value_enum)]
        side: Option<Side>,
    },
    /// Jump to a position in the clip.
    Seek {
        position_ms: u32,
    },
    /// Print peak envelopes of A and B as JSON.
    Waveform {
        #[arg(long, default_value_t = 100)]
        points: u32,
    },
    /// Match A's loudness to B.
    Match {
        #[arg(value_enum)]
        state: Switch,
    },
}

#[derive(Clone, Copy, ValueEnum)]
pub(super) enum Channel {
    Auto,
    Left,
    Right,
    Mix,
}

#[derive(Clone, Copy, ValueEnum)]
pub(super) enum Side {
    A,
    B,
}

#[derive(Clone, Copy, ValueEnum)]
pub(super) enum Switch {
    On,
    Off,
    Toggle,
}

#[derive(Clone, Copy, ValueEnum)]
pub(super) enum ScreensaverAction {
    On,
    Off,
    Toggle,
    /// Turn the selected monitors black until there is input.
    Start,
    Stop,
}

impl Switch {
    /// The state to set; `current` is asked only for a toggle.
    pub(super) fn resolve(
        self,
        current: impl FnOnce() -> anyhow::Result<bool>,
    ) -> anyhow::Result<bool> {
        Ok(match self {
            Switch::On => true,
            Switch::Off => false,
            Switch::Toggle => !current()?,
        })
    }
}

impl From<Side> for macafon_ipc::AbSide {
    fn from(side: Side) -> Self {
        match side {
            Side::A => Self::A,
            Side::B => Self::B,
        }
    }
}

impl From<Channel> for macafon_ipc::InputChannel {
    fn from(channel: Channel) -> Self {
        match channel {
            Channel::Auto => Self::Auto,
            Channel::Left => Self::Left,
            Channel::Right => Self::Right,
            Channel::Mix => Self::Mix,
        }
    }
}

#[derive(Subcommand)]
pub(super) enum DisplayCommand {
    List,
    Apply {
        id: String,
    },
    Next,
    Revert,
    AllOn,
    Save {
        name: String,
        #[arg(long, default_value = "monitor")]
        icon: String,
    },
}

#[cfg(test)]
mod display_tests {
    use super::*;

    #[test]
    fn display_commands_accept_default_list_save_icon_and_global_json() {
        let cli = Cli::try_parse_from(["macafon", "ctl", "display", "--json"]).expect("list");
        assert!(matches!(
            cli.command,
            Some(Top::Ctl {
                json: true,
                command: Ctl::Display { command: None }
            })
        ));
        let cli = Cli::try_parse_from([
            "macafon",
            "ctl",
            "display",
            "save",
            "Work desk",
            "--icon",
            "briefcase",
            "--json",
        ])
        .expect("save");
        assert!(
            matches!(cli.command, Some(Top::Ctl { json: true, command: Ctl::Display { command: Some(DisplayCommand::Save { name, icon }) } }) if name == "Work desk" && icon == "briefcase")
        );
        for args in [
            vec!["list"],
            vec!["apply", "work"],
            vec!["next"],
            vec!["revert"],
            vec!["all-on"],
        ] {
            let command = ["macafon", "ctl", "display"].into_iter().chain(args);
            assert!(Cli::try_parse_from(command).is_ok());
        }
    }
}
