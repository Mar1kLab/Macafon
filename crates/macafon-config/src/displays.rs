//! `[displays]`: saved monitor layouts (PRD §8.5) and the OLED screen saver (§8.7).

use macafon_ipc::{DisplayIdentity, DisplayMonitor, DisplayProfile, ScreensaverPrefs};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DisplaysConfig {
    /// In the user's order.
    pub profiles: Vec<DisplayProfile>,
    /// DISP-004: profile id → the monitor sets (`monitor_set_key`) it was kept on; applying it
    /// on one of them again needs no confirmation.
    pub confirmed: BTreeMap<String, Vec<String>>,
    pub screensaver: ScreensaverConfig,
}

/// `[displays.screensaver]`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScreensaverConfig {
    #[serde(flatten)]
    pub prefs: ScreensaverPrefs,
    /// Monitors it leaves alone, so that a new monitor is covered.
    pub skipped: Vec<DisplayIdentity>,
}

impl ScreensaverConfig {
    pub fn covers(&self, monitor: &DisplayIdentity, connected: &[DisplayMonitor]) -> bool {
        !self
            .skipped
            .iter()
            .any(|saved| same_monitor(saved, monitor, connected))
    }

    pub fn set_covered(
        &mut self,
        monitor: &DisplayIdentity,
        connected: &[DisplayMonitor],
        covered: bool,
    ) {
        self.skipped
            .retain(|saved| !same_monitor(saved, monitor, connected));
        if !covered {
            self.skipped.push(monitor.clone());
        }
    }
}

/// ADR-0006: by path, then by EDID and serial, then by an EDID only one monitor has.
fn same_monitor(
    saved: &DisplayIdentity,
    monitor: &DisplayIdentity,
    connected: &[DisplayMonitor],
) -> bool {
    let has_path = |path: &str| {
        connected
            .iter()
            .any(|m| m.identity.path.eq_ignore_ascii_case(path))
    };
    if saved.path.eq_ignore_ascii_case(&monitor.path) {
        return true;
    }
    if has_path(&saved.path) || !saved.edid.eq_ignore_ascii_case(&monitor.edid) {
        return false;
    }
    let same_edid = connected
        .iter()
        .filter(|m| m.identity.edid.eq_ignore_ascii_case(&saved.edid));
    match (&saved.serial, &monitor.serial) {
        (Some(a), Some(b)) if a == b => true,
        _ => same_edid.count() == 1,
    }
}

impl DisplaysConfig {
    pub fn profile(&self, id: &str) -> Option<&DisplayProfile> {
        self.profiles.iter().find(|profile| profile.id == id)
    }

    /// A new id from the name: `work`, `work-2`, …
    pub fn next_id(&self, name: &str) -> String {
        let mut base: String = name
            .trim()
            .to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '-' })
            .collect::<String>()
            .split('-')
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("-");
        if base.is_empty() {
            base = "profile".into();
        }
        let mut id = base.clone();
        let mut n = 2;
        while self.profile(&id).is_some() {
            id = format!("{base}-{n}");
            n += 1;
        }
        id
    }

    pub fn is_confirmed(&self, id: &str, set_key: &str) -> bool {
        self.confirmed
            .get(id)
            .is_some_and(|sets| sets.iter().any(|set| set == set_key))
    }
}

/// The set of connected monitors, order-independent: sorted EDID ids (with serials) joined.
pub fn monitor_set_key<'a>(
    monitors: impl IntoIterator<Item = &'a macafon_ipc::DisplayIdentity>,
) -> String {
    let mut ids: Vec<String> = monitors
        .into_iter()
        .map(|identity| match &identity.serial {
            Some(serial) => format!("{}:{serial}", identity.edid),
            None => identity.edid.clone(),
        })
        .collect();
    ids.sort();
    ids.join(",")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity(edid: &str, serial: Option<&str>, path: &str) -> DisplayIdentity {
        DisplayIdentity {
            edid: edid.into(),
            serial: serial.map(Into::into),
            path: path.into(),
        }
    }

    #[test]
    fn ids_come_from_names_and_stay_unique() {
        let mut config = DisplaysConfig::default();
        assert_eq!(config.next_id("  Work: 3 screens "), "work-3-screens");
        assert_eq!(config.next_id("!!!"), "profile");
        config.profiles.push(DisplayProfile {
            id: "work".into(),
            name: "Work".into(),
            icon: "monitor".into(),
            monitors: Vec::new(),
            output_device: None,
        });
        assert_eq!(config.next_id("Work"), "work-2");
    }

    #[test]
    fn a_skipped_monitor_is_found_on_another_port_but_never_mixed_up_with_its_twin() {
        let monitor = |identity: DisplayIdentity| DisplayMonitor {
            name: identity.path.clone(),
            identity,
            built_in: false,
            layout: None,
            modes: Vec::new(),
            hdr_supported: false,
        };
        let twins = [
            monitor(identity("A", None, "port1")),
            monitor(identity("A", None, "port2")),
        ];
        let mut config = ScreensaverConfig::default();
        config.set_covered(&twins[0].identity, &twins, false);
        assert!(!config.covers(&twins[0].identity, &twins));
        assert!(config.covers(&twins[1].identity, &twins));
        // The only monitor of its model now, on a new port.
        let moved = [monitor(identity("A", None, "port3"))];
        assert!(!config.covers(&moved[0].identity, &moved));
        config.set_covered(&moved[0].identity, &moved, true);
        assert!(config.skipped.is_empty());
    }

    #[test]
    fn monitor_sets_ignore_order_and_ports() {
        let a = identity("GSM5B7F", Some("123"), r"\\?\DISPLAY#GSM5B7F#1");
        let b = identity("DEL4123", None, r"\\?\DISPLAY#DEL4123#2");
        let b_other_port = identity("DEL4123", None, r"\\?\DISPLAY#DEL4123#7");
        assert_eq!(
            monitor_set_key([&a, &b]),
            monitor_set_key([&b_other_port, &a])
        );
        assert_ne!(monitor_set_key([&a]), monitor_set_key([&a, &b]));
    }
}
