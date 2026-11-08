<script>
  import { kwh, euros } from '../lib/energy-live.svelte.js';
  import { deviceSeries, detailSeries } from '../lib/energy-series.js';
  import { measuredAmount, selectedAmount, chartBuckets, chartSummary, stackedParts } from '../lib/energy-breakdown.js';
  import { t, locale } from '../../lib/i18n.svelte.js';

  /** Bars over 24 h / 30 days / 12 months, stacked by what drew it
   *  (`by` = 'devices': circuits, appliances, lights, the rest) or as
   *  billed ('tariff': off-peak and peak). Hovering a bar, the legend says
   *  what each part drew in it. */
  let { range = 'day', by = 'devices' } = $props();

  const RANGES = {
    hour: { step: 'hour', count: 24 },
    day: { step: 'day', count: 30 },
    month: { step: 'month', count: 12 },
  };

  let report = $state(null);
  let error = $state('');
  let hover = $state(null);

  $effect(() => {
    const { step, count } = RANGES[range];
    error = '';
    hover = null;
    fetch(`/api/energy/series?step=${step}&count=${count}`)
      .then(async (r) => {
        if (r.ok) return r.json();
        throw new Error((await r.json().catch(() => ({}))).error ?? `HTTP ${r.status}`);
      })
      .then((r) => (report = r))
      .catch((e) => (error = e.message));
  });

  // Hour by hour, the Linky (whole kWh) is too coarse: circuits then.
  const meters = $derived(report?.meters ?? []);
  const circuits = $derived(meters.filter((m) => m.role === 'circuit'));
  const grid = $derived(meters.filter((m) => m.role === 'grid'));
  const byCircuit = $derived(range === 'hour' || !grid.length);
  const parts = $derived(deviceSeries(meters));
  const details = $derived(by === 'devices' ? detailSeries(meters) : []);
  const measuredParts = $derived(by === 'devices' || (byCircuit && circuits.length > 0));

  const series = $derived.by(() => {
    if (measuredParts) return parts;
    const billed = grid.length ? grid : meters.filter((m) => m.role === 'total');
    return billed.map((m) => ({
      id: m.id,
      name: /hc|creuse/i.test(m.id + m.name) ? t('energie.hc') : /hp|pleine/i.test(m.id + m.name) ? t('energie.hp') : m.name,
      color: /hc|creuse/i.test(m.id + m.name) ? 'var(--cool)' : 'var(--warm)',
    }));
  });

  const bars = $derived(report ? chartBuckets(report, series, details,
    (bucket) => measuredParts ? measuredAmount(meters, bucket.meters) : selectedAmount(bucket, series)) : []);

  let W = $state(720);
  const H = 240;
  const B = 24;
  const T = 18;
  const max = $derived(niceMax(bars.reduce((largest, bar) => Math.max(largest, bar.kwh ?? 0,
    ...bar.parts.map((part) => part.a.kwh ?? 0), ...bar.details.map((part) => part.a.kwh ?? 0)), 0)));
  const slot = $derived(bars.length ? W / bars.length : 0);
  const y = (v) => T + (H - B - T) * (1 - v / max);

  function niceMax(v) {
    if (v <= 0) return 1;
    const p = 10 ** Math.floor(Math.log10(v));
    return [1, 2, 2.5, 5, 10].map((m) => m * p).filter(Number.isFinite).find((m) => m >= v) ?? v;
  }

  const tz = $derived(report?.timezone);
  function tick(ts, i) {
    const d = new Date(ts);
    if (range === 'hour') return i % 4 === 0 ? `${d.toLocaleTimeString(locale(), { hour: '2-digit', timeZone: tz })}` : '';
    if (range === 'day') return i % 6 === 0 ? d.toLocaleDateString(locale(), { day: 'numeric', month: 'short', timeZone: tz }) : '';
    return d.toLocaleDateString(locale(), { month: 'short', timeZone: tz }).replace('.', '');
  }
  function when(ts) {
    const d = new Date(ts);
    const s =
      range === 'hour'
        ? d.toLocaleString(locale(), { weekday: 'long', hour: '2-digit', minute: '2-digit', timeZone: tz })
        : range === 'day'
          ? d.toLocaleDateString(locale(), { weekday: 'long', day: 'numeric', month: 'long', timeZone: tz })
          : d.toLocaleDateString(locale(), { month: 'long', year: 'numeric', timeZone: tz });
    return s.charAt(0).toUpperCase() + s.slice(1);
  }

  const totals = $derived(chartSummary(bars, series, details));
  const shown = $derived(hover != null ? bars[hover] : null);
  const legend = $derived(shown ? chartSummary([shown], series, details).per : totals.per);
</script>

{#if error}
  <p class="muted">{t('energie.chart.indisponible', { error })}</p>
{:else if !report}
  <p class="muted">{t('energie.chargement')}</p>
{:else}
  <div class="readout" aria-live="polite">
    {#if shown}
      <span class="when">{when(shown.start)}</span>
      <strong class="num">{shown.kwh == null ? t('energie.indisponible') : `${kwh(shown.kwh)} kWh`}</strong>
      {#if shown.cost != null}<span class="num">{euros(shown.cost, report.currency)}</span>{/if}
    {:else}
      <span class="when">{t('energie.chart.periode')}</span>
      <strong class="num">{totals.kwh == null ? t('energie.indisponible') : `${kwh(totals.kwh)} kWh`}</strong>
      {#if totals.cost != null}<span class="num">{euros(totals.cost, report.currency)}</span>{/if}
    {/if}
  </div>

  <div class="plot" bind:clientWidth={W}>
  <svg viewBox="0 0 {W} {H}" height={H} role="img" aria-label={t('energie.chart.conso')} onpointerleave={() => (hover = null)}>
    {#each [0.5, 1] as f (f)}
      <line x1="0" x2={W} y1={y(max * f)} y2={y(max * f)} class="rule" />
    {/each}
    {#each bars as bar, i (bar.start)}
      {@const x = i * slot + slot * 0.16}
      {@const w = slot * 0.68}
      <g class:dim={hover != null && hover !== i}>
        <rect x={i * slot} y="0" width={slot} height={H} class="hit" role="presentation" onpointerenter={() => (hover = i)} />
        {#each stackedParts(bar.parts) as seg, k (seg.p.s.id)}
          {#if seg.p.a.kwh > 0}
            <rect {x} width={w} y={y(seg.top)} height={Math.max(0, y(seg.base) - y(seg.top) - (k ? 1.5 : 0))} rx={Math.min(5, w / 3)} fill={seg.p.s.color} />
          {/if}
        {/each}
        {#each bar.details as detail (detail.s.id)}
          {#if detail.a.kwh != null}
            <line x1={x} x2={x + w} y1={y(detail.a.kwh)} y2={y(detail.a.kwh)} stroke={detail.s.color} stroke-width="2" stroke-dasharray="3 2" />
          {/if}
        {/each}
      </g>
      <text x={x + w / 2} y={H - 4} class="axis" text-anchor="middle">{tick(bar.start, i)}</text>
    {/each}
    {#each [0.5, 1] as f (f)}
      <text x="2" y={y(max * f) - 5} class="axis halo">{kwh(max * f)} kWh</text>
    {/each}
  </svg>
  </div>

  {#if details.length}<p class="muted">{t('energie.estimations_separees')}</p>{/if}
  {#if !totals.complete || totals.per.some((row) => !row.complete)}<p class="muted">{t('energie.historique_partiel')}</p>{/if}
  {#if details.some((row) => row.estimated)}<p class="muted">{t('energie.historique_estime')}</p>{/if}
  <ul class="legend" class:hovering={shown}>
    {#each legend as row (row.s.id)}
      <li>
        <i style="background:{row.s.color}"></i>
        <span>{row.s.name}{#if row.s.estimated} <small class="muted">≈</small>{/if}</span>
        <b class="num">{row.kwh == null ? t('energie.indisponible') : `${kwh(row.kwh)} kWh`}</b>
        <small class="muted num">{row.cost == null ? t('energie.cout_indisponible') : euros(row.cost, report.currency)}</small>
      </li>
      {#if !row.complete}
        {#each row.children ?? [] as child (child.s.id)}
          <li>
            <i style="background:{row.s.color}"></i>
            <span>{t('energie.dont', { name: child.s.name })} ≈</span>
            <b class="num">{child.kwh == null ? t('energie.indisponible') : `${kwh(child.kwh)} kWh`}</b>
            <small class="muted num">{child.cost == null ? t('energie.cout_indisponible') : euros(child.cost, report.currency)}</small>
          </li>
        {/each}
      {/if}
    {/each}
  </ul>
{/if}

<style>
  .readout {
    display: flex;
    align-items: baseline;
    flex-wrap: wrap;
    gap: 6px 14px;
    min-height: 36px;
    margin-bottom: 8px;
  }

  .when {
    color: var(--ink-3);
    font-weight: 600;
    font-size: 14px;
  }

  .readout strong {
    font-size: 24px;
    font-weight: 650;
    letter-spacing: -0.02em;
  }

  .plot {
    width: 100%;
    min-width: 0;
    overflow: hidden;
  }

  /* The width follows the card (never the other way round). */
  svg {
    display: block;
    width: 100%;
    touch-action: pan-y;
  }

  .rule {
    stroke: var(--line);
    stroke-dasharray: 3 5;
  }

  .axis {
    font-size: 11px;
    fill: var(--ink-3);
    font-weight: 600;
  }

  .hit {
    fill: transparent;
  }

  .halo {
    paint-order: stroke;
    stroke: var(--surface);
    stroke-width: 4px;
    stroke-linejoin: round;
  }

  g {
    transition: opacity 0.2s;
  }

  g.dim {
    opacity: 0.4;
  }

  .legend {
    list-style: none;
    margin: 16px 0 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
    gap: 8px 20px;
  }

  .legend li {
    display: grid;
    grid-template-columns: auto 1fr auto;
    align-items: baseline;
    gap: 2px 10px;
    font-size: 14px;
  }

  .legend i {
    width: 10px;
    height: 10px;
    border-radius: 4px;
    align-self: center;
  }

  .legend small {
    grid-column: 3;
    justify-self: end;
    font-size: 12px;
  }

  .legend b {
    font-weight: 650;
  }
</style>
