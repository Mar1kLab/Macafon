// The OLED screen saver of the mock daemon (PRD §8.7). It never starts by itself; "Start now"
// covers the selected monitors for a few seconds. `?screensaver=on|media` starts it on, with a
// video on the first monitor.
import { DaemonError } from '../client';
import type { DisplayMonitor, Event, ScreensaverPatch, ScreensaverPrefs, ScreensaverState } from '../protocol';
import { clone } from './helpers';

const BLACK_MS = 4000;

export class MockScreensaver {
  private prefs: ScreensaverPrefs = {
    enabled: false,
    idle_timeout_s: 300,
    detect_media: true,
    per_monitor_media: true,
    block_on_muted: false,
    per_monitor_input: false,
    check_interval_ms: 1000,
    pixel_shift_px: 0,
    debug_log: false,
  };
  private skipped = new Set<string>();
  private active = false;
  private timer: ReturnType<typeof setTimeout> | undefined;

  constructor(
    private emit: (event: Event) => void,
    private monitors: () => DisplayMonitor[],
    private mode: string | null,
  ) {
    if (mode) this.prefs.enabled = true;
  }

  get state(): ScreensaverState {
    return clone({
      prefs: this.prefs,
      monitors: this.monitors()
        .filter((monitor) => monitor.layout && !monitor.layout.mirror_of)
        .map((monitor, index) => {
          const selected = !this.skipped.has(monitor.identity.path);
          return {
            identity: monitor.identity,
            name: monitor.name,
            selected,
            active: this.active && selected,
            media: this.mode === 'media' && index === 0 && selected && !this.active,
          };
        }),
      log_path: 'C:\\Users\\Alex\\AppData\\Local\\Macafon\\oled-screensaver.log',
    });
  }

  call(method: string, p: Record<string, unknown>): ScreensaverState {
    switch (method) {
      case 'screensaver.get':
        return this.state;
      case 'screensaver.set':
        Object.assign(this.prefs, p.patch as ScreensaverPatch);
        return this.changed();
      case 'screensaver.set_monitor':
        if (p.selected) this.skipped.delete(String(p.path));
        else this.skipped.add(String(p.path));
        return this.changed();
      case 'screensaver.start':
        if (!this.state.monitors.some((monitor) => monitor.selected)) {
          throw new DaemonError('invalid_params', 'no monitor is selected for the OLED screen saver');
        }
        return this.cover(true);
      case 'screensaver.stop':
        return this.cover(false);
      default:
        throw new DaemonError('bad_request', `unknown method ${method}`);
    }
  }

  /** The monitors were changed by a display profile. */
  changed(): ScreensaverState {
    const state = this.state;
    this.emit({ event: 'screensaver.changed', data: state });
    return state;
  }

  private cover(on: boolean): ScreensaverState {
    clearTimeout(this.timer);
    this.active = on;
    if (on) this.timer = setTimeout(() => this.cover(false), BLACK_MS);
    return this.changed();
  }
}
