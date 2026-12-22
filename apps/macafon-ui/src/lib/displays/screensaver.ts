// OLED screen saver helpers (§8.7).
import { t } from '../i18n';

/** `250 ms`, `15 s`, `5 min`. */
export function formatSpan(ms: number): string {
  if (ms < 1000) return t('displays.screensaver.ms', { value: ms });
  if (ms % 60_000 === 0) return t('displays.screensaver.minutes', { value: ms / 60_000 });
  return t('displays.screensaver.seconds', { value: ms / 1000 });
}

/** Dropdown options; a value set elsewhere (the config file) is listed in its place. */
export function choices(values: readonly number[], current: number, label: (value: number) => string): { value: number; label: string }[] {
  return [...new Set([...values, current])].sort((a, b) => a - b).map((value) => ({ value, label: label(value) }));
}
