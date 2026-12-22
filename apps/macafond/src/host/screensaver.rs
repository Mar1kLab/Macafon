//! OLED screen saver (PRD §8.7): settings and state are the control loop's; the platform
//! backend watches input and media on its own thread while it is needed.

use super::DaemonHost;
#[cfg(not(windows))]
use macafon_ipc::{ErrorBody, ErrorCode, Request};

#[cfg(not(windows))]
impl DaemonHost {
    pub(super) fn respond_screensaver(
        &mut self,
        _request: Request,
    ) -> Result<serde_json::Value, ErrorBody> {
        Err(ErrorBody::new(
            ErrorCode::NotFound,
            "the OLED screen saver is not available on this platform",
        ))
    }
}

#[cfg(windows)]
pub(crate) use windows::Runtime;

/// The troubleshooting log, next to the daemon's own.
#[cfg(windows)]
pub(crate) const LOG_FILE: &str = "oled-screensaver.log";

#[cfg(windows)]
mod windows {
    use super::super::{ControlMessage, reply};
    use super::*;
    use macafon_backend::ControlSender;
    use macafon_backend_windows::screensaver::{Monitor, MonitorStatus, Screensaver, Settings};
    use macafon_ipc::{
        DisplayMonitor, ErrorBody, ErrorCode, Event, Request, ScreensaverMonitor, ScreensaverState,
    };
    use std::time::{Duration, Instant};

    #[derive(Default)]
    pub(crate) struct Runtime {
        control: Option<ControlSender<ControlMessage>>,
        /// Only while it is on, or black after a manual start.
        saver: Option<Screensaver>,
        applied: Option<Settings>,
        status: Vec<MonitorStatus>,
    }

    /// Monitors that show their own part of the desktop: a mirror is covered with its source.
    fn covered(monitor: &DisplayMonitor) -> Option<(i32, i32)> {
        monitor
            .layout
            .as_ref()
            .filter(|layout| layout.mirror_of.is_none())
            .map(|layout| (layout.x, layout.y))
    }

    impl DaemonHost {
        pub(crate) fn start_screensaver(&mut self, control: ControlSender<ControlMessage>) {
            self.screensaver.control = Some(control);
            if let Err(error) = self.sync_screensaver() {
                tracing::warn!(%error, "Cannot start the OLED screen saver");
            }
        }

        pub(crate) fn stop_screensaver(&mut self) {
            self.screensaver.control = None;
            self.close_screensaver();
        }

        fn close_screensaver(&mut self) {
            self.screensaver.saver = None;
            self.screensaver.applied = None;
            self.screensaver.status.clear();
        }

        fn screensaver_settings(&self) -> Settings {
            let config = &self.config.displays.screensaver;
            let prefs = &config.prefs;
            let connected = self.display_monitors();
            Settings {
                enabled: prefs.enabled,
                idle_timeout: Duration::from_secs(prefs.idle_timeout_s.into()),
                check_interval: Duration::from_millis(prefs.check_interval_ms.into()),
                pixel_shift_px: i32::try_from(prefs.pixel_shift_px).unwrap_or_default(),
                detect_media: prefs.detect_media,
                per_monitor_media: prefs.per_monitor_media,
                block_on_muted: prefs.block_on_muted,
                per_monitor_input: prefs.per_monitor_input,
                debug: prefs.debug_log,
                monitors: connected
                    .iter()
                    .filter_map(|monitor| {
                        let (x, y) = covered(monitor)?;
                        Some(Monitor {
                            id: monitor.identity.path.clone(),
                            x,
                            y,
                            selected: config.covers(&monitor.identity, connected),
                        })
                    })
                    .collect(),
            }
        }

        /// Follow the settings and the monitors; a saver that has nothing to do is closed.
        fn sync_screensaver(&mut self) -> Result<(), ErrorBody> {
            let settings = self.screensaver_settings();
            let black = self.screensaver.status.iter().any(|status| status.active);
            if !settings.enabled && !black {
                self.close_screensaver();
                return Ok(());
            }
            self.apply_screensaver(settings)
        }

        fn apply_screensaver(&mut self, settings: Settings) -> Result<(), ErrorBody> {
            let Some(control) = self.screensaver.control.clone() else {
                return Ok(());
            };
            if let Some(saver) = &self.screensaver.saver {
                // Monitor events also come for unrelated USB devices.
                if self.screensaver.applied.as_ref() != Some(&settings) {
                    saver.configure(settings.clone());
                }
            } else {
                let saver = Screensaver::spawn(settings.clone(), move |status| {
                    let _ = control.send(ControlMessage::ScreensaverChanged(status));
                })
                .map_err(|error| ErrorBody::new(ErrorCode::Internal, error.to_string()))?;
                self.screensaver.saver = Some(saver);
            }
            self.screensaver.applied = Some(settings);
            Ok(())
        }

        /// The backend covered or uncovered a monitor, or found media on one.
        pub(crate) fn screensaver_reported(&mut self, status: Vec<MonitorStatus>) {
            if self.screensaver.saver.is_none() || self.screensaver.status == status {
                return;
            }
            let was_black = self.screensaver.status.iter().any(|status| status.active);
            let black = status.iter().any(|status| status.active);
            self.screensaver.status = status;
            // A manual start of a saver that is off is over.
            if was_black && !black && !self.config.displays.screensaver.prefs.enabled {
                self.close_screensaver();
            }
            self.screensaver_changed();
        }

        /// Monitors were connected, moved or turned off.
        pub(crate) fn screensaver_monitors_changed(&mut self) {
            if let Err(error) = self.sync_screensaver() {
                tracing::warn!(%error, "Cannot update the OLED screen saver");
            }
            self.screensaver_changed();
        }

        pub(crate) fn screensaver_state(&self) -> ScreensaverState {
            let config = &self.config.displays.screensaver;
            let connected = self.display_monitors();
            ScreensaverState {
                prefs: config.prefs.clone(),
                monitors: connected
                    .iter()
                    .filter(|monitor| covered(monitor).is_some())
                    .map(|monitor| {
                        let status = self
                            .screensaver
                            .status
                            .iter()
                            .find(|status| status.id == monitor.identity.path);
                        ScreensaverMonitor {
                            identity: monitor.identity.clone(),
                            name: monitor.name.clone(),
                            selected: config.covers(&monitor.identity, connected),
                            active: status.is_some_and(|status| status.active),
                            media: status.is_some_and(|status| status.media),
                        }
                    })
                    .collect(),
                log_path: macafon_config::state_dir()
                    .map(|directory| directory.join(LOG_FILE).display().to_string())
                    .unwrap_or_default(),
            }
        }

        fn screensaver_changed(&mut self) {
            self.hub
                .broadcast(&Event::ScreensaverChanged(self.screensaver_state()));
            self.update_tray();
        }

        pub(in crate::host) fn respond_screensaver(
            &mut self,
            request: Request,
        ) -> Result<serde_json::Value, ErrorBody> {
            match request {
                Request::ScreensaverGet => return reply(self.screensaver_state()),
                Request::ScreensaverSet { patch } => {
                    let previous = self.config.displays.screensaver.prefs.clone();
                    self.config.displays.screensaver.prefs.apply(patch);
                    if let Err(error) = self.sync_screensaver() {
                        self.config.displays.screensaver.prefs = previous;
                        return Err(error);
                    }
                    self.changed_at = Some(Instant::now());
                }
                Request::ScreensaverSetMonitor { path, selected } => {
                    let connected = self.display_monitors().to_vec();
                    let monitor = connected
                        .iter()
                        .find(|monitor| monitor.identity.path == path)
                        .ok_or_else(|| {
                            ErrorBody::new(ErrorCode::NotFound, "this monitor is not connected")
                        })?;
                    self.config.displays.screensaver.set_covered(
                        &monitor.identity,
                        &connected,
                        selected,
                    );
                    self.sync_screensaver()?;
                    self.changed_at = Some(Instant::now());
                }
                Request::ScreensaverStart => {
                    let settings = self.screensaver_settings();
                    if !settings.monitors.iter().any(|monitor| monitor.selected) {
                        return Err(ErrorBody::new(
                            ErrorCode::InvalidParams,
                            "no monitor is selected for the OLED screen saver",
                        ));
                    }
                    self.apply_screensaver(settings)?;
                    if let Some(saver) = &self.screensaver.saver {
                        saver.start();
                    }
                }
                Request::ScreensaverStop => {
                    if let Some(saver) = &self.screensaver.saver {
                        saver.stop();
                    }
                }
                _ => {
                    return Err(ErrorBody::new(
                        ErrorCode::BadRequest,
                        "not a screen saver request",
                    ));
                }
            }
            self.screensaver_changed();
            reply(self.screensaver_state())
        }
    }
}
