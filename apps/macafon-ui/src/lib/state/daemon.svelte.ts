// UI state mirrored from the daemon. The UI only talks IPC (AGENTS.md §5): every change is a
// request, and the daemon's reply or event is the truth.

import { SvelteMap } from 'svelte/reactivity';
import { DaemonClient, DaemonError, type DaemonStatus, type Transport } from '../ipc/client';
import type {
  AbState,
  AutostartState,
  CalibrationState,
  ChainSettings,
  ChannelSettings,
  CloseAction,
  Device,
  DictationPrefsPatch,
  DictationResult,
  DictationState,
  DisplaysState,
  ScreensaverState,
  UpdateComponent,
  UpdatesState,
  Event,
  Hello,
  HotkeysState,
  MicState,
  MixerState,
  OsdPrefs,
  OverlayPrefs,
  Preferences,
  PresetInfo,
  OutputControl,
  SoundDeckPlayback,
  SoundDeckPrefsPatch,
  SoundDeckDownload,
  SoundDeckState,
} from '../ipc/protocol';
import { PROTOCOL_VERSION, SOUNDDECK_UPLOAD_CHUNK_BYTES } from '../ipc/protocol';
import { t } from '../i18n';

type PrefsPatch = {
  volume_step_pct?: number;
  quantum_frames?: number;
  close_action?: CloseAction;
  osd?: OsdPrefs;
  overlay?: OverlayPrefs;
  main_monitor?: string;
};
import { deviceMeterBus, dictationLevelBus, meterBus, mixerMeterBus } from './meters';
import { PrefsQueue, withPatch } from './prefsQueue';

export interface Toast {
  id: number;
  title: string;
  message?: string;
  tone: 'info' | 'danger';
}

/** Changes closer together than this form one undo step (a slider drag, a wheel spin). */
const UNDO_GESTURE_MS = 600;
const UNDO_DEPTH = 100;
const METER_HZ = 60;
const ONBOARDING_KEY = 'macafon.onboarding';

/** The library's formats (`SUPPORTED_EXTENSIONS` in macafon-sounddeck). */
export const SOUND_EXTENSIONS = ['mp3', 'wav', 'ogg', 'flac', 'm4a', 'aac'];

export function isSoundFile(name: string): boolean {
  return SOUND_EXTENSIONS.includes(name.split('.').pop()?.toLowerCase() ?? '');
}

function base64(bytes: Uint8Array): string {
  let binary = '';
  for (let i = 0; i < bytes.length; i += 0x8000) {
    binary += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  }
  return btoa(binary);
}

export class DaemonStore {
  readonly client: DaemonClient;
  status = $state<DaemonStatus>({ state: 'connecting' });
  /** Platform and capability flags; the UI hides what the platform lacks by these (§19.1). */
  hello = $state.raw<Hello | null>(null);
  mic = $state.raw<MicState | null>(null);
  presets = $state.raw<PresetInfo[]>([]);
  devices = $state.raw<Device[]>([]);
  ab = $state.raw<AbState | null>(null);
  calibration = $state.raw<CalibrationState>({ state: 'idle' });
  autostart = $state.raw<AutostartState | null>(null);
  mixer = $state.raw<MixerState | null>(null);
  outputControls = $state.raw<OutputControl[]>([]);
  hotkeys = $state.raw<HotkeysState | null>(null);
  prefs = $state.raw<Preferences | null>(null);
  /** The library and its preferences (§7.6); `null` where the platform has no sounddeck. */
  sounddeck = $state.raw<SoundDeckState | null>(null);
  /** Progress of the playing sound, updated about 10 times a second. */
  sounddeckPlayback = $state.raw<SoundDeckPlayback | null>(null);
  /** Dictation (§8.4); `null` where the platform has none. */
  dictation = $state.raw<DictationState | null>(null);
  /** Saved monitor layouts (§8.5); `null` where the platform has none. */
  displays = $state.raw<DisplaysState | null>(null);
  /** The OLED screen saver (§8.7), where the platform has it. */
  screensaver = $state.raw<ScreensaverState | null>(null);
  /** App and tool updates (§8.6); `null` for a daemon without them. */
  updates = $state.raw<UpdatesState | null>(null);
  /** The latest TRY IT result, shown in the panel and not kept in the history. */
  dictationTest = $state.raw<DictationResult | null>(null);
  /** Files being added to the library: name → 0…1. */
  uploads = $state<Record<string, number>>({});
  toasts = $state<Toast[]>([]);
  canUndo = $state(false);
  /** Bumped to ask the TEST panel to record a clip (calibration → "Listen A/B"). */
  recordRequest = $state(0);
  canRedo = $state(false);
  /** First-run flow (PRD §9.2); finishing or skipping it is a UI preference of this WebView. */
  onboarding = $state(localStorage.getItem(ONBOARDING_KEY) !== 'done');

  private nextToast = 1;
  /** Settings waiting to be sent while a `mic.set` is in flight; the latest wins. */
  private queued: ChainSettings | null = null;
  private inFlight = false;
  private micGeneration = 0;
  private micAction: Promise<void> | null = null;
  /** Counts device/preset selections and disconnects; an edit deferred behind one is
   * replayed only if no newer selection superseded it. */
  private selections = 0;
  /** Events seen while `load` runs: each carries a full state newer than the snapshot. */
  private loadEvents: Set<Event['event']> | null = null;
  private undoStack: ChainSettings[] = [];
  private redoStack: ChainSettings[] = [];
  private lastEditAt = 0;
  private metersOn = false;
  private deviceMetersOn = false;
  /** Components showing per-device levels; the daemon meters every input only while > 0. */
  private deviceWatchers = 0;
  /** `watchMeters` callers. */
  private meterWatchers = 0;
  private recoveryShown: string | null = null;
  /** APP-003: icon name → `data:` URL, `null` when the daemon found none. */
  private icons = new SvelteMap<string, string | null>();
  private iconsPending = new Set<string>();
  /** Channel settings waiting while a `channel.set` for that channel is in flight. */
  private channelQueue = new Map<string, ChannelSettings>();
  private channelInFlight = new Set<string>();

  constructor(
    transport: Transport,
    readonly mock: boolean,
    /** Live meters; off in the quick panel, which shares the bridge with the main window. */
    readonly meters = true,
  ) {
    this.client = new DaemonClient(transport);
    transport.onStatus((status) => this.onStatus(status));
    transport.onEvent((event) => this.onEvent(event));
    document.addEventListener('visibilitychange', () => this.syncMeters());
  }

  get connected(): boolean {
    return this.status.state === 'connected';
  }

  get windows(): boolean {
    return this.hello?.platform === 'windows';
  }

  /** EQ and effects on channels and Master (WIN-CH-006: none on Windows). */
  get channelFx(): boolean {
    return this.hello?.capabilities.channel_fx ?? true;
  }

  get sounddeckAvailable(): boolean {
    return this.hello?.capabilities.sounddeck ?? false;
  }

  /** The look of the hotkey popup, overlay and tray panel (HK-006): Sketch unless Classic
   * was picked, also before the preferences arrive. */
  get sketch(): boolean {
    return this.prefs?.osd.look !== 'classic';
  }

  get displaysAvailable(): boolean {
    return this.hello?.capabilities.displays ?? false;
  }

  get dictationAvailable(): boolean {
    return this.hello?.capabilities.dictation ?? false;
  }

  /** Windows without VB-CABLE: processing runs, but no app can hear it (WIN-MIC-001). */
  get cableMissing(): boolean {
    return this.windows && this.mic !== null && !this.mic.virtual_mic_ready;
  }

  retry(): void {
    this.client.transport.retry();
  }

  // --- Connection -------------------------------------------------------------------------

  private onStatus(status: DaemonStatus) {
    const was = this.status.state;
    this.status = status;
    if (status.state === 'connected' && was !== 'connected') {
      this.metersOn = false;
      this.deviceMetersOn = false;
      void this.load();
    }
    if (status.state !== 'connected') {
      this.micGeneration++;
      this.selections++;
      this.queued = null;
      this.micAction = null;
      this.undoStack = [];
      this.redoStack = [];
      this.lastEditAt = -Infinity;
      this.syncHistory();
      this.metersOn = false;
      this.deviceMetersOn = false;
      meterBus.reset();
      deviceMeterBus.reset();
      mixerMeterBus.reset();
    }
  }

  private async load() {
    const events = new Set<Event['event']>();
    this.loadEvents = events;
    // An event that arrived during loading is newer than the snapshot; keep it.
    const fresh = (event: Event['event']) => !events.has(event);
    try {
      const [hello, mic, presets, devices, ab, calibration, autostart, mixer, hotkeys, prefs] = await Promise.all([
        this.client.call('hello', { protocol: PROTOCOL_VERSION, client: 'macafon-ui' }),
        this.client.call('mic.get'),
        this.client.call('presets.list'),
        this.client.call('devices.list'),
        this.client.call('ab.get'),
        this.client.call('calibration.get'),
        this.client.call('autostart.get'),
        this.client.call('mixer.get'),
        this.client.call('hotkeys.get'),
        this.client.call('prefs.get'),
      ]);
      this.hello = hello;
      if (fresh('prefs.changed')) this.prefs = prefs;
      if (fresh('mixer.changed')) this.mixer = mixer;
      if (fresh('hotkeys.changed')) this.hotkeys = hotkeys;
      if (fresh('mic.changed')) this.applyMic(mic);
      if (fresh('presets.changed')) this.presets = presets;
      if (fresh('devices.changed')) this.devices = devices;
      if (fresh('ab.changed')) this.ab = ab;
      if (fresh('calibration.changed')) this.calibration = calibration;
      this.autostart = autostart;
      const outputControls = await this.client.call('output_controls.list');
      if (fresh('output_controls.changed')) this.outputControls = outputControls;
      if (hello.capabilities.sounddeck) {
        const sounddeck = await this.client.call('sounddeck.get');
        if (fresh('sounddeck.changed')) this.sounddeck = sounddeck;
        if (fresh('sounddeck.playback')) this.sounddeckPlayback = sounddeck.playback;
      } else {
        this.sounddeck = null;
        this.sounddeckPlayback = null;
      }
      const dictation = hello.capabilities.dictation ? await this.client.call('dictation.get') : null;
      if (fresh('dictation.changed')) this.dictation = dictation;
      const displays = hello.capabilities.displays ? await this.client.call('displays.get') : null;
      if (fresh('displays.changed')) this.displays = displays;
      const screensaver = hello.capabilities.screensaver ? await this.client.call('screensaver.get') : null;
      if (fresh('screensaver.changed')) this.screensaver = screensaver;
      // An older daemon has no updates: the section stays hidden.
      const updates = await this.client.call('updates.get').catch(() => null);
      if (fresh('updates.changed')) this.updates = updates;
      this.syncMeters();
    } catch (error) {
      this.fail(error);
    } finally {
      if (this.loadEvents === events) this.loadEvents = null;
    }
  }

  /** Live meters in a window that has them off (the overlay's mic level) until the returned
   * function is called; the bridge keeps the daemon's stream while any window wants it. */
  watchMeters(): () => void {
    this.meterWatchers++;
    this.syncMeters();
    let stopped = false;
    return () => {
      if (stopped) return;
      stopped = true;
      this.meterWatchers--;
      this.syncMeters();
    };
  }

  /** Live levels of every microphone (MIC-002) until the returned function is called. */
  watchDevices(): () => void {
    this.deviceWatchers++;
    this.syncDeviceMeters();
    let stopped = false;
    return () => {
      if (stopped) return;
      stopped = true;
      this.deviceWatchers--;
      this.syncDeviceMeters();
    };
  }

  private syncDeviceMeters() {
    const want = this.meters && this.connected && this.deviceWatchers > 0 && document.visibilityState === 'visible';
    if (want === this.deviceMetersOn) return;
    this.deviceMetersOn = want;
    if (!want) deviceMeterBus.reset();
    if (!this.connected) return;
    this.client.call(want ? 'devices.subscribe' : 'devices.unsubscribe').catch((error) => {
      this.deviceMetersOn = !want;
      this.fail(error);
    });
  }

  /** Meters flow only while the window is visible (MTR-004, NFR-R7). */
  private syncMeters() {
    this.syncDeviceMeters();
    const want = (this.meters || this.meterWatchers > 0) && this.connected && document.visibilityState === 'visible';
    if (want === this.metersOn) return;
    this.metersOn = want;
    const request = want
      ? this.client.call('meters.subscribe', { hz: METER_HZ })
      : this.client.call('meters.unsubscribe');
    request.catch((error) => {
      this.metersOn = !want;
      this.fail(error);
    });
    if (!want) {
      meterBus.reset();
      mixerMeterBus.reset();
    }
  }

  private onEvent(event: Event) {
    this.loadEvents?.add(event.event);
    switch (event.event) {
      case 'output_controls.changed':
        this.outputControls = event.data;
        break;
      case 'meters':
        meterBus.latest = event.data;
        meterBus.receivedAt = performance.now();
        break;
      case 'mic.changed':
        this.applyMic(event.data);
        break;
      case 'calibration.changed':
        this.calibration = event.data;
        break;
      case 'ab.changed':
        this.ab = event.data;
        break;
      case 'presets.changed':
        this.presets = event.data;
        break;
      case 'devices.changed':
        this.devices = event.data;
        break;
      case 'devices.meter':
        deviceMeterBus.peaks.set(event.data.name, event.data.peak_dbfs);
        break;
      case 'mixer.changed':
        this.applyMixer(event.data);
        break;
      case 'prefs.changed':
        this.applyPrefs(event.data);
        break;
      case 'hotkeys.changed':
        this.hotkeys = event.data;
        break;
      case 'mixer.meters':
        mixerMeterBus.update(event.data);
        break;
      case 'sounddeck.changed':
        this.applySoundDeck(event.data);
        break;
      case 'sounddeck.downloads':
        this.applyDownloads(event.data);
        break;
      case 'sounddeck.playback':
        this.sounddeckPlayback = event.data;
        break;
      case 'dictation.changed':
        this.applyDictation(event.data);
        break;
      case 'updates.changed':
        this.updates = event.data;
        break;
      case 'displays.changed':
        this.displays = event.data;
        break;
      case 'screensaver.changed':
        this.screensaver = event.data;
        break;
      case 'dictation.level':
        dictationLevelBus.rms = event.data.rms_dbfs;
        dictationLevelBus.peak = event.data.peak_dbfs;
        dictationLevelBus.receivedAt = performance.now();
        break;
      case 'dictation.result':
        if (event.data.outcome === 'test') this.dictationTest = event.data;
        break;
      case 'mic.noise_fallback':
        this.toast(t('mic.toastNoiseFallback'), { message: t('mic.toastNoiseFallbackBody'), tone: 'danger' });
        break;
    }
  }

  /** While our own edits are pending, their settings are newer than any echo; mute and
   * bypass are the daemon's (hotkeys change them, `mic.set` never does). */
  private applyMic(state: MicState, authoritative = false) {
    const previous = this.mic;
    const profileChanged = previous && (previous.device !== state.device || previous.active_device !== state.active_device);
    if (previous && (profileChanged || previous.preset !== state.preset)) {
      this.micGeneration++;
      this.queued = null;
      if (profileChanged) {
        this.undoStack = [];
        this.redoStack = [];
        this.lastEditAt = -Infinity;
        this.syncHistory();
      }
      this.mic = state;
    } else if (!authoritative && (this.inFlight || this.queued)) {
      if (previous) {
        const { muted, bypass } = state.settings;
        this.mic = { ...state, settings: { ...previous.settings, muted, bypass } };
      }
    } else {
      this.mic = state;
    }
    // The daemon replaced an unreadable config with defaults; say so once per backup.
    const recovery = state.config_recovery;
    if (recovery && recovery.backup !== this.recoveryShown) {
      this.recoveryShown = recovery.backup;
      this.toast(t('errors.configRecovered'), {
        message: t('errors.configRecoveredBody', { backup: recovery.backup }),
        tone: 'danger',
      });
    }
    if (previous && previous.input_connected !== state.input_connected && state.device) {
      this.toast(state.input_connected ? t('mic.toastReconnected') : t('mic.toastDisconnected'), {
        tone: state.input_connected ? 'info' : 'danger',
      });
    }
  }

  // --- Mixer ------------------------------------------------------------------------------

  /** Pending fader drags are newer than any echo; keep their settings. */
  private applyMixer(state: MixerState) {
    const previous = this.mixer;
    if (previous && (this.channelInFlight.size > 0 || this.channelQueue.size > 0)) {
      state = {
        ...state,
        channels: state.channels.map((channel) => {
          if (!this.channelInFlight.has(channel.id) && !this.channelQueue.has(channel.id)) return channel;
          const local = previous.channels.find((c) => c.id === channel.id);
          return local ? { ...channel, settings: local.settings } : channel;
        }),
      };
    }
    this.mixer = state;
  }

  async setMixer(request: Promise<MixerState>): Promise<void> {
    const state = await this.run(request);
    if (state) this.applyMixer(state);
  }

  /** Optimistic channel edit; rapid changes of one channel coalesce into one request. */
  editChannel(id: string, change: (settings: ChannelSettings) => void): void {
    const mixer = this.mixer;
    const channel = mixer?.channels.find((c) => c.id === id);
    if (!mixer || !channel) return;
    const settings = structuredClone(channel.settings);
    change(settings);
    this.mixer = {
      ...mixer,
      channels: mixer.channels.map((c) => (c.id === id ? { ...c, settings } : c)),
    };
    this.sendChannel(id, settings);
  }

  private sendChannel(id: string, settings: ChannelSettings) {
    if (this.channelInFlight.has(id)) {
      this.channelQueue.set(id, settings);
      return;
    }
    this.channelInFlight.add(id);
    this.client
      .call('channel.set', { id, settings })
      .then((state) => {
        this.channelInFlight.delete(id);
        if (!this.channelQueue.has(id)) this.applyMixer(state);
      })
      .catch((error) => {
        this.channelInFlight.delete(id);
        this.fail(error);
        void this.client.call('mixer.get').then((state) => this.applyMixer(state));
      })
      .finally(() => {
        const next = this.channelQueue.get(id);
        this.channelQueue.delete(id);
        if (next) this.sendChannel(id, next);
      });
  }

  /** Master fader changes coalesce like channel edits: the latest value wins. */
  private masterPending: { volume_pct?: number; muted?: boolean } | null = null;
  private masterInFlight = false;

  setMaster(change: { volume_pct?: number; muted?: boolean }): void {
    const mixer = this.mixer;
    if (!mixer) return;
    this.mixer = {
      ...mixer,
      master_volume_pct: change.volume_pct ?? mixer.master_volume_pct,
      master_muted: change.muted ?? mixer.master_muted,
    };
    if (this.masterInFlight) {
      this.masterPending = { ...this.masterPending, ...change };
      return;
    }
    this.masterInFlight = true;
    this.client
      .call('mixer.set_master', { volume_pct: change.volume_pct ?? null, muted: change.muted ?? null })
      .catch((error) => this.fail(error))
      .finally(() => {
        this.masterInFlight = false;
        const next = this.masterPending;
        this.masterPending = null;
        if (next) this.setMaster(next);
      });
  }

  /** The image for an app icon name; asks the daemon once and is `null` until it answers. */
  appIcon(name: string | null): string | null {
    if (!name) return null;
    const known = this.icons.get(name);
    if (known !== undefined) return known;
    if (this.connected && !this.iconsPending.has(name)) {
      this.iconsPending.add(name);
      this.client
        .call('apps.icon', { icon: name })
        .then((url) => this.icons.set(name, url))
        .catch(() => this.icons.set(name, null))
        .finally(() => this.iconsPending.delete(name));
    }
    return null;
  }

  /** CH-008 app volume: optimistic, and a drag sends only the latest value per app. */
  private appVolumePending = new Map<string, number>();
  private appVolumeInFlight = new Set<string>();

  setAppVolume(key: string, volume_pct: number): void {
    const mixer = this.mixer;
    if (mixer) {
      this.mixer = { ...mixer, apps: mixer.apps.map((a) => (a.key === key ? { ...a, volume_pct } : a)) };
    }
    if (this.appVolumeInFlight.has(key)) {
      this.appVolumePending.set(key, volume_pct);
      return;
    }
    this.appVolumeInFlight.add(key);
    this.client
      .call('apps.set_volume', { app_key: key, volume_pct })
      .catch((error) => this.fail(error))
      .finally(() => {
        this.appVolumeInFlight.delete(key);
        const next = this.appVolumePending.get(key);
        this.appVolumePending.delete(key);
        if (next !== undefined) this.setAppVolume(key, next);
      });
  }

  // --- SoundDeck ---------------------------------------------------------------------------

  private sounddeckPrefs = new PrefsQueue<SoundDeckPrefsPatch, SoundDeckState>(
    (patch) => this.client.call('sounddeck.set_prefs', { patch }),
    () => this.run(this.client.call('sounddeck.get')),
    (state) => this.applySoundDeck(state),
    (error) => this.fail(error),
  );

  /** A volume drag keeps its local value until the last request is answered. */
  private applySoundDeck(state: SoundDeckState) {
    const prefs = this.sounddeckPrefs.keepEditing(state.prefs, this.sounddeck?.prefs);
    this.sounddeck = { ...state, prefs };
    this.sounddeckPlayback = state.playback;
    this.noteFinishedDownloads(state.downloads);
  }

  private applyDownloads(downloads: SoundDeckDownload[]) {
    if (this.sounddeck) this.sounddeck = { ...this.sounddeck, downloads };
    this.noteFinishedDownloads(downloads);
  }

  /** Download states already seen, so a finished download is announced once (SND-009). */
  private downloadStates = new Map<string, SoundDeckDownload['state']>();

  /** A finished download becomes a sound in the list: announce it and drop its row. */
  private noteFinishedDownloads(downloads: SoundDeckDownload[]) {
    const seen = this.downloadStates;
    this.downloadStates = new Map(downloads.map((download) => [download.id, download.state]));
    for (const download of downloads) {
      if (download.state !== 'done' || seen.get(download.id) === 'done') continue;
      this.toast(t('sounddeck.link.added', { name: download.title ?? download.url }), { tone: 'info' });
      // Every window sees it; the first dismissal wins and the others find nothing to dismiss.
      this.client.call('sounddeck.download_dismiss', { download_id: download.id }).catch(() => {});
    }
  }

  /** Download a sound from a page link with the user's yt-dlp (SND-009). */
  async downloadSound(url: string, category: string | null): Promise<boolean> {
    return (await this.run(this.client.call('sounddeck.download', { url, category }))) !== undefined;
  }

  cancelDownload(id: string) {
    void this.run(this.client.call('sounddeck.download_cancel', { download_id: id }));
  }

  dismissDownload(id: string) {
    void this.run(this.client.call('sounddeck.download_dismiss', { download_id: id }));
  }

  /** `null`: look for yt-dlp on PATH. */
  async setDownloaderPath(path: string | null): Promise<void> {
    await this.run(this.client.call('sounddeck.set_downloader_path', { path }));
  }

  /** Ask GitHub for the latest versions now (UPD-002); results arrive as `updates.changed`. */
  checkUpdates() {
    void this.run(this.client.call('updates.check'));
  }

  /** Download and install a tool, or download / run the app installer (UPD-003, UPD-005). */
  installUpdate(component: UpdateComponent) {
    void this.run(this.client.call('updates.install', { component }));
  }

  cancelUpdate(component: UpdateComponent) {
    void this.run(this.client.call('updates.cancel', { component }));
  }

  removeTool(component: UpdateComponent) {
    void this.run(this.client.call('updates.remove', { component }));
  }

  openRelease(component: UpdateComponent) {
    void this.run(this.client.call('updates.open_release', { component }));
  }

  setCheckUpdatesAutomatically(enabled: boolean) {
    if (this.updates) this.updates = { ...this.updates, check_automatically: enabled };
    void this.run(this.client.call('updates.set_check_automatically', { enabled }));
  }

  /** Look for yt-dlp again (after installing it) and show the result. */
  async checkDownloader(): Promise<void> {
    const downloader = await this.run(this.client.call('sounddeck.check_downloader'));
    if (downloader && this.sounddeck) this.sounddeck = { ...this.sounddeck, downloader };
  }

  async setSoundDeck(request: Promise<SoundDeckState | null>): Promise<boolean> {
    const state = await this.run(request.then((value) => value ?? this.sounddeck));
    if (state) this.applySoundDeck(state);
    return state !== undefined;
  }

  /** Optimistic preference change; a slider drag sends only the latest values. */
  setSoundDeckPrefs(patch: SoundDeckPrefsPatch): void {
    const sounddeck = this.sounddeck;
    if (!sounddeck) return;
    this.sounddeck = { ...sounddeck, prefs: withPatch(sounddeck.prefs, patch) };
    this.sounddeckPrefs.push(patch);
  }

  playSound(id: string): void {
    this.client.call('sounddeck.play', { id }).catch((error) => this.fail(error));
  }

  stopSound(): void {
    this.client.call('sounddeck.stop').catch((error) => this.fail(error));
  }

  /** Add files to the library through the daemon, in chunks that fit one protocol line. */
  async uploadSounds(files: Iterable<File>, category: string | null): Promise<number> {
    let added = 0;
    for (const file of files) {
      if (!isSoundFile(file.name)) {
        this.toast(t('sounddeck.unsupported', { name: file.name }), { tone: 'danger' });
        continue;
      }
      const key = file.name;
      const uploadId = `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
      this.uploads = { ...this.uploads, [key]: 0 };
      try {
        let offset = 0;
        do {
          const chunk = new Uint8Array(await file.slice(offset, offset + SOUNDDECK_UPLOAD_CHUNK_BYTES).arrayBuffer());
          const done = offset + chunk.length >= file.size;
          const state = await this.client.call('sounddeck.upload', {
            upload_id: uploadId,
            file_name: file.name,
            category,
            offset,
            data: base64(chunk),
            done,
          });
          offset += chunk.length;
          this.uploads = { ...this.uploads, [key]: file.size ? offset / file.size : 1 };
          if (state) this.applySoundDeck(state);
        } while (offset < file.size);
        added++;
      } catch (error) {
        this.fail(error);
      } finally {
        const { [key]: _, ...rest } = this.uploads;
        this.uploads = rest;
      }
    }
    return added;
  }

  // --- Dictation --------------------------------------------------------------------------

  private dictationPrefs = new PrefsQueue<DictationPrefsPatch, DictationState>(
    (patch) => this.client.call('dictation.set_prefs', { patch }),
    () => this.run(this.client.call('dictation.get')),
    (state) => this.applyDictation(state),
    (error) => this.fail(error),
  );

  /** A slider drag keeps its local value until the last request is answered. */
  private applyDictation(state: DictationState) {
    const prefs = this.dictationPrefs.keepEditing(state.prefs, this.dictation?.prefs);
    this.dictation = { ...state, prefs };
  }

  async setDictation(request: Promise<DictationState | null>): Promise<boolean> {
    const state = await this.run(request.then((value) => value ?? this.dictation));
    if (state) this.applyDictation(state);
    return state !== undefined;
  }

  // --- App preferences -------------------------------------------------------------------

  private appPrefs = new PrefsQueue<PrefsPatch, Preferences>(
    (patch) =>
      this.client.call('prefs.set', {
        volume_step_pct: patch.volume_step_pct ?? null,
        quantum_frames: patch.quantum_frames ?? null,
        close_action: patch.close_action ?? null,
        osd: patch.osd ?? null,
        overlay: patch.overlay ?? null,
        ...(patch.main_monitor !== undefined ? { main_monitor: patch.main_monitor } : {}),
      }),
    () => this.run(this.client.call('prefs.get')),
    (prefs) => this.applyPrefs(prefs),
    (error) => this.fail(error),
  );

  /** Fields still being edited keep their local values over replies and events. */
  private applyPrefs(prefs: Preferences) {
    this.prefs = this.appPrefs.keepEditing(prefs, this.prefs ?? undefined);
  }

  /** Optimistic preference change. `osd` and `overlay` are whole objects, so each change
   * builds on the previous one before any reply arrives instead of on stale state. */
  setPrefs(patch: PrefsPatch): void {
    const prefs = this.prefs;
    if (!prefs) return;
    this.prefs = withPatch(prefs, patch);
    this.appPrefs.push(patch);
  }

  /** Optimistic preference change; rapid changes send only the latest values. */
  setDictationPrefs(patch: DictationPrefsPatch): void {
    const dictation = this.dictation;
    if (!dictation) return;
    this.dictation = { ...dictation, prefs: withPatch(dictation.prefs, patch) };
    this.dictationPrefs.push(patch);
  }

  // --- Chain edits --------------------------------------------------------------------------

  /** Optimistically change the chain and send it; rapid changes coalesce into one request. */
  edit(change: (settings: ChainSettings) => void): void {
    if (this.micAction) {
      // Applying the pending selection itself bumps `micGeneration`; only a newer selection
      // or a disconnect discards the edit.
      const selection = this.selections;
      void this.micAction.then(() => {
        if (selection === this.selections) this.edit(change);
      });
      return;
    }
    const mic = this.mic;
    if (!mic) return;
    const draft = structuredClone(mic.settings);
    change(draft);
    this.recordUndo(mic.settings);
    this.mic = { ...mic, settings: draft };
    this.send(draft);
  }

  private recordUndo(before: ChainSettings) {
    const now = performance.now();
    if (now - this.lastEditAt > UNDO_GESTURE_MS) {
      this.undoStack.push(structuredClone(before));
      if (this.undoStack.length > UNDO_DEPTH) this.undoStack.shift();
      this.redoStack = [];
    }
    this.lastEditAt = now;
    this.syncHistory();
  }

  private syncHistory() {
    this.canUndo = this.undoStack.length > 0;
    this.canRedo = this.redoStack.length > 0;
  }

  /** DSP-008: undo and redo restore the chain but keep the current mute and bypass. */
  undo(): void {
    this.travel(this.undoStack, this.redoStack);
  }

  redo(): void {
    this.travel(this.redoStack, this.undoStack);
  }

  private travel(from: ChainSettings[], to: ChainSettings[]) {
    if (this.micAction) return;
    const mic = this.mic;
    const target = from.pop();
    if (!mic || !target) return;
    to.push(structuredClone(mic.settings));
    const settings = { ...target, muted: mic.settings.muted, bypass: mic.settings.bypass };
    this.lastEditAt = 0;
    this.mic = { ...mic, settings };
    this.send(settings);
    this.syncHistory();
  }

  private send(settings: ChainSettings) {
    if (this.inFlight) {
      this.queued = settings;
      return;
    }
    this.inFlight = true;
    const generation = this.micGeneration;
    this.client
      .call('mic.set', { settings })
      .then((state) => {
        if (generation === this.micGeneration && !this.queued) this.applyMic(state, true);
      })
      .catch((error) => {
        this.fail(error);
        // Resynchronise with the daemon after a rejected change.
        if (generation === this.micGeneration) {
          void this.run(this.client.call('mic.get')).then((state) => {
            if (state && generation === this.micGeneration && !this.queued) this.applyMic(state, true);
          });
        }
      })
      .finally(() => {
        this.inFlight = false;
        const next = this.queued;
        this.queued = null;
        if (next) this.send(next);
      });
  }

  // --- Discrete actions ---------------------------------------------------------------------

  async run<T>(request: Promise<T>): Promise<T | undefined> {
    try {
      return await request;
    } catch (error) {
      this.fail(error);
      return undefined;
    }
  }

  /** A displays request; the reply is the new state. `false` when it failed (and was shown). */
  async setDisplays(request: Promise<DisplaysState>): Promise<boolean> {
    const state = await this.run(request);
    if (state) this.displays = state;
    return state !== undefined;
  }

  /** A screen saver request; the reply is the new state. `false` when it failed (and was shown). */
  async setScreensaver(request: Promise<ScreensaverState>): Promise<boolean> {
    const state = await this.run(request);
    if (state) this.screensaver = state;
    return state !== undefined;
  }

  /** DISP-002: apply a profile; a missing monitor is named in a toast (DISP-007). */
  async applyDisplayProfile(id: string): Promise<void> {
    const ok = await this.setDisplays(this.client.call('displays.apply', { id }));
    const info = this.displays?.profiles.find((entry) => entry.profile.id === id);
    if (ok && info && info.missing.length > 0) {
      this.toast(t('displays.toastMissing', { names: info.missing.join(', ') }));
    }
  }

  async setMic(request: Promise<MicState>, supersedeEdits = false): Promise<void> {
    if (!supersedeEdits) {
      const generation = this.micGeneration;
      const state = await this.run(request);
      if (state && generation === this.micGeneration) this.applyMic(state);
      return;
    }
    const generation = ++this.micGeneration;
    this.selections++;
    this.queued = null;
    const action = this.run(request).then((state) => {
      if (state && generation === this.micGeneration) this.applyMic(state, true);
    });
    this.micAction = action;
    try {
      await action;
    } finally {
      if (this.micAction === action) this.micAction = null;
    }
  }

  async selectPreset(id: string): Promise<void> {
    if (this.mic) this.recordUndo(this.mic.settings);
    this.lastEditAt = 0;
    await this.setMic(this.client.call('mic.set_preset', { preset: id }), true);
  }

  // --- Onboarding ---------------------------------------------------------------------------

  startOnboarding(): void {
    this.onboarding = true;
  }

  finishOnboarding(): void {
    this.onboarding = false;
    localStorage.setItem(ONBOARDING_KEY, 'done');
  }

  // --- Toasts -------------------------------------------------------------------------------

  toast(title: string, options: { message?: string; tone?: Toast['tone'] } = {}): void {
    const id = this.nextToast++;
    this.toasts.push({ id, title, message: options.message, tone: options.tone ?? 'info' });
    setTimeout(() => this.dismiss(id), 5000);
  }

  dismiss(id: number): void {
    const index = this.toasts.findIndex((toast) => toast.id === id);
    if (index >= 0) this.toasts.splice(index, 1);
  }

  fail(error: unknown): void {
    if (error instanceof DaemonError) {
      const message = error.code === 'already_exists' ? t('errors.alreadyExists') : error.message;
      this.toast(t('errors.generic'), { message, tone: 'danger' });
    } else {
      this.toast(t('errors.generic'), { message: String(error), tone: 'danger' });
    }
  }
}
