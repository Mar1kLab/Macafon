import { describe, expect, it } from 'vitest';
import type { SoundInfo } from '../ipc/protocol';
import { FAVORITES, formatDuration, formatOrder, inScope, matches, parseOrder, sortSounds, type SoundSort } from './format';

const sound = (name: string, extra: Partial<SoundInfo> = {}): SoundInfo => ({
  id: name,
  name,
  category: null,
  duration_ms: 1000,
  volume_pct: 100,
  favorite: false,
  play_count: 0,
  last_played_unix_ms: null,
  added_unix_ms: 0,
  error: null,
  ...extra,
});

const by = (key: SoundSort, reversed = false) => ({ by: key, reversed });

describe('sounddeck list', () => {
  it('formats durations for short effects and long tracks', () => {
    expect(formatDuration(2400, true)).toBe('0:02.4');
    expect(formatDuration(9999, true)).toBe('0:10.0');
    expect(formatDuration(65_000)).toBe('1:05');
    expect(formatDuration(3_725_000)).toBe('1:02:05');
    expect(formatDuration(null)).toBe('–:––');
  });

  it('filters by words in any order and sorts with numbers in names', () => {
    const memes = sound('Vine boom', { category: 'Memes', favorite: true, play_count: 3 });
    expect(matches(memes, 'memes BOOM')).toBe(true);
    expect(matches(memes, 'airhorn')).toBe(false);
    expect(inScope(memes, FAVORITES)).toBe(true);
    expect(inScope(memes, '')).toBe(false);
    const names = sortSounds([sound('Clip 10'), sound('Clip 2'), memes], by('name')).map((s) => s.name);
    expect(names).toEqual(['Clip 2', 'Clip 10', 'Vine boom']);
    expect(sortSounds([sound('a'), memes], by('plays'))[0]).toBe(memes);
    const old = sound('Old', { added_unix_ms: 1 });
    const fresh = sound('Fresh', { added_unix_ms: 2 });
    expect(sortSounds([old, fresh], by('added'))[0]).toBe(fresh);
    expect(sortSounds([fresh, old], by('added', true))[0]).toBe(old);
  });

  it('keeps sounds without the sorted value last in both directions', () => {
    const list = [sound('Never'), sound('Early', { last_played_unix_ms: 1 }), sound('Late', { last_played_unix_ms: 2 })];
    expect(sortSounds(list, by('recent')).map((s) => s.name)).toEqual(['Late', 'Early', 'Never']);
    expect(sortSounds(list, by('recent', true)).map((s) => s.name)).toEqual(['Early', 'Late', 'Never']);
    const shortcuts = new Map([['sounddeck_play.Late', 'Ctrl+1']]);
    expect(sortSounds(list, by('shortcut'), { shortcuts })[0]!.name).toBe('Late');
  });

  it('keeps favorites on top only when asked, sorted among themselves', () => {
    const list = [sound('B', { favorite: true }), sound('A'), sound('C', { favorite: true })];
    expect(sortSounds(list, by('name', true), { favoritesFirst: true }).map((s) => s.name)).toEqual(['C', 'B', 'A']);
    expect(sortSounds(list, by('name')).map((s) => s.name)).toEqual(['A', 'B', 'C']);
  });

  it('reads the orders older versions saved', () => {
    expect(parseOrder('newest')).toEqual(by('added'));
    expect(parseOrder('oldest')).toEqual(by('added', true));
    expect(parseOrder(formatOrder(by('duration', true)))).toEqual(by('duration', true));
    expect(parseOrder('bogus')).toBeNull();
  });
});
