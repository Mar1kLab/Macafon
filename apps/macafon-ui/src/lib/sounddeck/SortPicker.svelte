<script lang="ts">
  // The order of a sound list (SND-005, SND-006): what to sort by, and a button that turns the
  // direction around. Its hint names the direction in the words of the key: "Shortest first".
  import { ArrowDownNarrowWide, ArrowDownWideNarrow } from '@lucide/svelte';
  import Dropdown from '../components/Dropdown.svelte';
  import { tip } from '../components/tooltip.svelte';
  import { t } from '../i18n';
  import { directionLabel, sortOptions, type SoundOrder } from './format';

  let { order, width, onchange }: { order: SoundOrder; width?: string; onchange: (order: SoundOrder) => void } = $props();

  const options = sortOptions();
  const direction = $derived(directionLabel(order));
</script>

<div class="picker">
  <Dropdown label={t('sounddeck.sort')} {options} value={order.by} {width} onchange={(by) => onchange({ by, reversed: false })} />
  <button class="direction" aria-label={t('sounddeck.sortReverse', { direction })} {@attach tip(t('sounddeck.sortReverse', { direction }))} onclick={() => onchange({ ...order, reversed: !order.reversed })}>
    {#if order.reversed}<ArrowDownNarrowWide size={14} strokeWidth={1.5} />{:else}<ArrowDownWideNarrow size={14} strokeWidth={1.5} />{/if}
  </button>
</div>

<style>
  .picker { display: flex; align-items: center; gap: var(--space-1); min-width: 0; }
  .picker > :global(.dropdown) { flex: 1; }
  .direction { flex: none; display: inline-flex; align-items: center; justify-content: center; width: 30px; height: 30px; border: 1px solid var(--line); background: var(--bg-sunken); color: var(--muted); transition: border-color var(--dur) var(--ease), color var(--dur) var(--ease); }
  .direction:hover { border-color: var(--line-strong); color: var(--ink); }
  .direction:focus-visible { outline: 1px solid var(--ink); outline-offset: 2px; }
  @media (prefers-reduced-motion: reduce) { .direction { transition: none; } }
</style>
