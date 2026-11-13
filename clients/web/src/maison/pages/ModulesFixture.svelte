<script>
  import { onMount } from 'svelte';
  import { t, locale } from '../../lib/i18n.svelte.js';
  import { createObserver } from '../../lib/mqtt-observer.js';
  let state = $state({ connected: false, modules: [], values: [], results: [] });
  let enabled = $state(false), failed = $state(false), point = $state(''), input = $state('true');
  let observer;
  const points = $derived(state.modules.flatMap(module => module.description?.devices.flatMap(device => device.points.filter(spec => spec.access.write).map(spec => `${device.id}/${spec.key}`)) ?? []));
  onMount(() => {
    observer = createObserver({ onChange: value => { state = value; } });
    let gone = false;
    fetch('/api/modules-fixture', { credentials: 'same-origin' }).then(async response => {
      if (!response.ok) throw new Error('unavailable'); const status = await response.json(); if (gone) return;
      enabled = status.enabled; if (!enabled) return;
      await observer.start(status, `${location.protocol === 'https:' ? 'wss:' : 'ws:'}//${location.host}/api/modules-fixture/mqtt`);
    }).catch(() => { if (!gone) failed = true; });
    return () => { gone = true; observer.close(); };
  });
  function request() { try { observer.request(point || points[0], JSON.parse(input)); } catch { failed = true; } }
</script>
<section class="module-fixture">
  {#if enabled}<h1>{t('modules.title')}</h1><p>{t('modules.simulation')}</p>{/if}
  {#if failed}<p role="alert">{t('modules.failed')}</p>{/if}
  {#if !enabled}<p>{t('modules.disabled')}</p>{:else}
    <p role="status">{state.connected ? t('modules.connected') : t('modules.offline')}</p>
    <table><thead><tr><th>{t('modules.point')}</th><th>{t('modules.value')}</th><th>{t('modules.quality')}</th></tr></thead><tbody>
      {#each state.values as sample (sample.point)}<tr><td>{sample.point}</td><td>{typeof sample.value === 'number' ? new Intl.NumberFormat(locale()).format(sample.value) : JSON.stringify(sample.value)}</td><td>{t(`modules.quality_${sample.stamp.quality}`)}</td></tr>{/each}
    </tbody></table>
    <form onsubmit={event => { event.preventDefault(); request(); }}>
      <label>{t('modules.point')}<select bind:value={point}>{#each points as id}<option value={id}>{id}</option>{/each}</select></label>
      <label>{t('modules.input')}<input bind:value={input} maxlength="256" /></label>
      <button disabled={!state.connected || !points.length}>{t('modules.encode')}</button>
    </form>
    <ul>{#each state.results as result (result.request_id)}<li>{result.request_id}: {result.status === 'snapshot' ? t('modules.snapshot') : result.status === 'retenue' ? t('modules.held') : t('modules.not_sent')}</li>{/each}</ul>
  {/if}
</section>
<style>
  .module-fixture { padding: 1.5rem; overflow: auto; } table { width: 100%; text-align: left; } th, td { padding: .5rem; } form, label { display: flex; gap: .5rem; flex-wrap: wrap; margin-block: 1rem; }
</style>
