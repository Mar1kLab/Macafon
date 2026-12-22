// SoundDeck list helpers: times, sorting and filtering, kept out of the components to test them.
import type { SoundInfo } from '../ipc/protocol';
import { t } from '../i18n';

/** `m:ss`, or `h:mm:ss` from an hour; tenths below ten seconds for short effects. */
export function formatDuration(ms: number | null, tenths = false): string {
  if (ms === null || !Number.isFinite(ms)) return '–:––';
  const total = Math.max(0, ms) / 1000;
  if (tenths && total < 10) return `0:${total.toFixed(1).padStart(4, '0')}`;
  const seconds = Math.floor(total);
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  const s = String(seconds % 60).padStart(2, '0');
  return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${s}` : `${m}:${s}`;
}

export type SoundSort = 'added' | 'name' | 'recent' | 'plays' | 'duration' | 'category' | 'shortcut';
export const SOUND_SORTS: readonly SoundSort[] = ['added', 'recent', 'plays', 'name', 'duration', 'category', 'shortcut'];

/** What a list is sorted by; `reversed` turns the key's usual direction around. */
export interface SoundOrder {
  by: SoundSort;
  reversed: boolean;
}

const SORT_KEY = 'macafon.sounddeck.sort';

/** The sort picker's options, in the order they are listed. */
export function sortOptions(): { value: SoundSort; label: string }[] {
  return SOUND_SORTS.map((value) => ({ value, label: t(`sounddeck.sorts.${value}`) }));
}

/** `Newest first`, `Z to A`. */
export const directionLabel = ({ by, reversed }: SoundOrder): string => t(`sounddeck.sortDirections.${by}${reversed ? 'Reversed' : ''}`);

/** An order as it is stored: the key, with a minus when reversed. `newest` and `oldest` are
 * keys of older versions. */
export const formatOrder = ({ by, reversed }: SoundOrder): string => (reversed ? `-${by}` : by);

export function parseOrder(saved: unknown): SoundOrder | null {
  if (saved === 'newest') return { by: 'added', reversed: false };
  if (saved === 'oldest') return { by: 'added', reversed: true };
  if (typeof saved !== 'string') return null;
  const reversed = saved.startsWith('-');
  const by = (reversed ? saved.slice(1) : saved) as SoundSort;
  return SOUND_SORTS.includes(by) ? { by, reversed } : null;
}

/** The order picked last; newest first until the user picks another. */
export const savedOrder = (): SoundOrder => parseOrder(localStorage.getItem(SORT_KEY)) ?? { by: 'added', reversed: false };

export function saveOrder(order: SoundOrder): void {
  localStorage.setItem(SORT_KEY, formatOrder(order));
}

/** `null` is every sound, `''` sounds outside categories, `*` favorites. */
export type SoundScope = string | null;
export const FAVORITES = '*';
export const UNCATEGORIZED = '';

export function inScope(sound: SoundInfo, scope: SoundScope): boolean {
  if (scope === null) return true;
  if (scope === FAVORITES) return sound.favorite;
  if (scope === UNCATEGORIZED) return sound.category === null;
  return sound.category === scope;
}

/** Every word of the query appears in the name or the category, in any case. */
export function matches(sound: SoundInfo, query: string): boolean {
  const haystack = `${sound.name} ${sound.category ?? ''}`.toLocaleLowerCase();
  return query
    .toLocaleLowerCase()
    .split(/\s+/)
    .filter(Boolean)
    .every((word) => haystack.includes(word));
}

interface SortContext {
  /** Shortcuts by hotkey action, to sort by them. */
  shortcuts?: ReadonlyMap<string, string | null>;
  /** Keep the favorites above the rest, each group in the order. */
  favoritesFirst?: boolean;
}

/** Sounds the key says nothing about (never played, unknown length, no category or shortcut)
 * stay last in both directions; equal ones are in name order. */
export function sortSounds(sounds: readonly SoundInfo[], { by, reversed }: SoundOrder, { shortcuts, favoritesFirst = false }: SortContext = {}): SoundInfo[] {
  const text = (a: string, b: string) => a.localeCompare(b, undefined, { numeric: true, sensitivity: 'base' });
  // Larger numbers first is the usual direction of dates and counts.
  const keys: Record<SoundSort, (sound: SoundInfo) => string | number | null> = {
    added: (sound) => -sound.added_unix_ms,
    name: (sound) => sound.name,
    recent: (sound) => (sound.last_played_unix_ms === null ? null : -sound.last_played_unix_ms),
    plays: (sound) => -sound.play_count,
    duration: (sound) => sound.duration_ms,
    category: (sound) => sound.category,
    shortcut: (sound) => shortcuts?.get(`sounddeck_play.${sound.id}`) ?? null,
  };
  const sign = reversed ? -1 : 1;
  return sounds
    .map((sound) => ({ sound, key: keys[by](sound) }))
    .sort((a, b) => {
      if (favoritesFirst && a.sound.favorite !== b.sound.favorite) return a.sound.favorite ? -1 : 1;
      if (a.key === null || b.key === null) {
        if (a.key !== b.key) return a.key === null ? 1 : -1;
        return text(a.sound.name, b.sound.name);
      }
      const order = typeof a.key === 'number' && typeof b.key === 'number' ? a.key - b.key : text(String(a.key), String(b.key));
      return order * sign || text(a.sound.name, b.sound.name);
    })
    .map(({ sound }) => sound);
}
