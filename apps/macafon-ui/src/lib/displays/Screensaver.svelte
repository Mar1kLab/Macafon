<script lang="ts">
  // OLED screen saver (§8.7) on the Displays screen: the switch and "Start now", the monitors it
  // covers with what each does now, when it starts, what holds it back, and fine tuning.
  import { Moon } from '@lucide/svelte';
  import Dropdown from '../components/Dropdown.svelte';
  import Toggle from '../components/Toggle.svelte';
  import { tip } from '../components/tooltip.svelte';
  import { SCREENSAVER_LIMITS, type ScreensaverMonitor, type ScreensaverPatch, type ScreensaverState } from '../ipc/protocol';
  import { displayShortcut } from '../settings/shortcut';
  import { daemon } from '../state';
  import { t } from '../i18n';
  import { choices, formatSpan } from './screensaver';

  let { saver }: { saver: ScreensaverState } = $props();

  const prefs = $derived(saver.prefs);
  const set = (patch: ScreensaverPatch) => daemon.setScreensaver(daemon.client.call('screensaver.set', { patch }));
  const shortcut = $derived(daemon.hotkeys?.bindings.find((binding) => binding.action === 'screensaver_start')?.shortcut ?? null);
  const nothingSelected = $derived(!saver.monitors.some((monitor) => monitor.selected));

  const idleOptions = $derived(choices([15, 30, 60, 120, 180, 300, 600, 900, 1200, 1800, 3600], prefs.idle_timeout_s, (value) => formatSpan(value * 1000)));
  const intervalOptions = $derived(choices([250, 500, 1000, 2000, 5000, 10_000], prefs.check_interval_ms, formatSpan));
  const shiftOptions = $derived(
    choices([0, 2, 4, 6, 8, 12, 16, 32, SCREENSAVER_LIMITS.pixel_shift_px[1]], prefs.pixel_shift_px, (value) => (value === 0 ? t('displays.off') : t('displays.screensaver.pixels', { value }))),
  );

  function mode(monitor: ScreensaverMonitor): string {
    const layout = daemon.displays?.monitors.find((item) => item.identity.path === monitor.identity.path)?.layout;
    return layout ? `${layout.mode.width}×${layout.mode.height}${layout.primary ? ` · ${t('displays.primary')}` : ''}` : '';
  }

  function status(monitor: ScreensaverMonitor): string {
    if (monitor.active) return t('displays.screensaver.black');
    if (!monitor.selected) return t('displays.screensaver.skipped');
    if (monitor.media) return t('displays.screensaver.media');
    return prefs.enabled ? t('displays.screensaver.waiting') : t('displays.off');
  }

  async function setAutostart(enabled: boolean) {
    const next = await daemon.run(daemon.client.call('autostart.set', { enabled }));
    if (next) daemon.autostart = next;
  }
</script>

{#snippet toggle(name: string, hint: string, checked: boolean, onchange: (on: boolean) => void, options: { disabled?: boolean; nested?: boolean } = {})}
  <div class="row" class:nested={options.nested} class:off={options.disabled}>
    <div>
      <p class="name">{name}</p>
      <p class="hint">{hint}</p>
    </div>
    <Toggle {checked} label={name} disabled={options.disabled} {onchange} />
  </div>
{/snippet}

<section aria-labelledby="displays-screensaver">
  <div class="section-head">
    <h2 id="displays-screensaver" class="hud-label" tabindex="-1">{t('displays.screensaver.title')}</h2>
    <span class="hint">{t('displays.screensaver.hint')}</span>
    <span class="spacer"></span>
    {#if shortcut}<kbd {@attach tip(t('displays.screensaver.start'))}>{displayShortcut(shortcut)}</kbd>{/if}
    <button class="btn" disabled={nothingSelected} {@attach tip(t('displays.screensaver.startHint'))} onclick={() => daemon.setScreensaver(daemon.client.call('screensaver.start'))}><Moon size={13} strokeWidth={1.5} />{t('displays.screensaver.start')}</button>
  </div>

  <div class="panel">
    <div class="row">
      <div>
        <p class="name">{t('displays.screensaver.enabled')}</p>
        <p class="hint">{t('displays.screensaver.enabledHint', { time: formatSpan(prefs.idle_timeout_s * 1000) })}</p>
      </div>
      <Toggle checked={prefs.enabled} label={t('displays.screensaver.enabled')} onchange={(enabled) => set({ enabled })} />
    </div>

    <div class="row monitors-row">
      <div>
        <p class="name">{t('displays.screensaver.monitors')}</p>
        <p class="hint">{t('displays.screensaver.monitorsHint')}</p>
      </div>
      <div class="monitors" role="group" aria-label={t('displays.screensaver.monitors')}>
        {#each saver.monitors as monitor (monitor.identity.path)}
          <button
            class="monitor"
            class:selected={monitor.selected}
            class:black={monitor.active}
            role="checkbox"
            aria-checked={monitor.selected}
            aria-label={`${monitor.name}, ${status(monitor)}`}
            onclick={() => daemon.setScreensaver(daemon.client.call('screensaver.set_monitor', { path: monitor.identity.path, selected: !monitor.selected }))}
          >
            <span class="box" aria-hidden="true"></span>
            <span class="monitor-name">{monitor.name}</span>
            <span class="mode">{mode(monitor)}</span>
            <span class="status" class:media={monitor.media}>{status(monitor)}</span>
          </button>
        {/each}
      </div>
    </div>

    <div class="row">
      <div>
        <p class="name">{t('displays.screensaver.idle')}</p>
        <p class="hint">{t('displays.screensaver.idleHint')}</p>
      </div>
      <Dropdown label={t('displays.screensaver.idle')} options={idleOptions} value={prefs.idle_timeout_s} width="160px" onchange={(idle_timeout_s) => set({ idle_timeout_s })} />
    </div>
    {@render toggle(t('displays.screensaver.perMonitorInput'), t('displays.screensaver.perMonitorInputHint'), prefs.per_monitor_input, (per_monitor_input) => set({ per_monitor_input }))}
    {@render toggle(t('displays.screensaver.detectMedia'), t('displays.screensaver.detectMediaHint'), prefs.detect_media, (detect_media) => set({ detect_media }))}
    {@render toggle(t('displays.screensaver.perMonitorMedia'), t('displays.screensaver.perMonitorMediaHint'), prefs.per_monitor_media, (per_monitor_media) => set({ per_monitor_media }), { nested: true, disabled: !prefs.detect_media })}
    {@render toggle(t('displays.screensaver.muted'), t('displays.screensaver.mutedHint'), prefs.block_on_muted, (block_on_muted) => set({ block_on_muted }), { nested: true, disabled: !prefs.detect_media })}
    <div class="row">
      <div>
        <p class="name">{t('displays.screensaver.pixelShift')}</p>
        <p class="hint">{t('displays.screensaver.pixelShiftHint')}</p>
      </div>
      <Dropdown label={t('displays.screensaver.pixelShift')} options={shiftOptions} value={prefs.pixel_shift_px} width="160px" onchange={(pixel_shift_px) => set({ pixel_shift_px })} />
    </div>
    <div class="row">
      <div>
        <p class="name">{t('displays.screensaver.interval')}</p>
        <p class="hint">{t('displays.screensaver.intervalHint')}</p>
      </div>
      <Dropdown label={t('displays.screensaver.interval')} options={intervalOptions} value={prefs.check_interval_ms} width="160px" onchange={(check_interval_ms) => set({ check_interval_ms })} />
    </div>
    {@render toggle(t('settings.startWithSystem'), t('displays.screensaver.autostartHint'), daemon.autostart?.enabled ?? false, setAutostart, { disabled: !daemon.autostart })}
    <div class="row">
      <div>
        <p class="name">{t('displays.screensaver.debug')}</p>
        <p class="hint">{t('displays.screensaver.debugHint')} <span class="path">{saver.log_path}</span></p>
      </div>
      <Toggle checked={prefs.debug_log} label={t('displays.screensaver.debug')} onchange={(debug_log) => set({ debug_log })} />
    </div>
  </div>
</section>

<style>
  p { margin: 0; }
  .section-head { display: flex; align-items: center; gap: var(--space-4); margin-bottom: 14px; }
  h2 { flex: none; color: var(--ink); outline: none; scroll-margin-top: var(--space-6); }
  .section-head .btn { flex: none; }
  .spacer { flex: 1; }
  .hint { font-size: var(--text-sm); color: var(--muted); max-width: 640px; }
  .panel { border: 1px solid var(--line); background: var(--bg-raised); padding: 0 16px; }
  .row { display: flex; align-items: center; justify-content: space-between; gap: var(--space-6); padding: 12px 0; border-top: 1px solid var(--line); }
  .row:first-child { border-top: 0; }
  .row > :first-child { min-width: 0; }
  .row > :global(:last-child) { flex: none; }
  .row.nested { padding-left: 20px; }
  .row.off .name { color: var(--muted); }
  .name { font-size: var(--text-md); color: var(--ink); }
  .path { font-family: var(--font-mono); font-size: var(--text-xs); overflow-wrap: anywhere; user-select: text; }
  kbd { flex: none; font-family: var(--font-mono); font-size: var(--text-xs); color: var(--muted); border: 1px solid var(--line); padding: 2px 6px; }

  .monitors-row { flex-direction: column; align-items: stretch; gap: var(--space-3); }
  .monitors { display: grid; grid-template-columns: repeat(auto-fill, minmax(200px, 1fr)); gap: var(--space-2); }
  .monitor { display: grid; grid-template-columns: auto minmax(0, 1fr); align-items: center; gap: 2px var(--space-3); padding: 10px 12px; border: 1px solid var(--line); background: var(--bg-sunken); text-align: left; color: var(--muted); transition: border-color var(--dur) var(--ease); }
  .monitor:hover { border-color: var(--line-strong); }
  .monitor.selected { border-color: var(--accent); }
  .monitor:focus-visible { outline: 1px solid var(--ink); outline-offset: 2px; }
  .box { width: 12px; height: 12px; border: 1px solid var(--line-strong); }
  .selected .box { border-color: var(--accent); background: var(--accent); }
  .monitor-name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--text-md); color: var(--ink); }
  .monitor:not(.selected) .monitor-name { color: var(--muted); }
  .mode, .status { grid-column: 2; font-family: var(--font-mono); font-size: var(--text-2xs); }
  .black .status { color: var(--accent-ink); }
  .status.media { color: var(--app-amber-ink); }
  @media (prefers-reduced-motion: reduce) { .monitor { transition: none; } }
</style>
