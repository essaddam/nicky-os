// What each part of the house drew, bucket by bucket (an hour, a day…),
// from an energy report (/api/energy/series). Circuits and the measured rest
// form the stack; appliances and light estimates remain separate annotations.

import { t } from '../../lib/i18n.svelte.js';

import { measuredSeries, annotationSeries } from './energy-breakdown.js';

/** Only measured circuit/rest components may be stacked or added. */
export function deviceSeries(meters) {
  return measuredSeries(meters, { rest: t('energie.reste') });
}

/** Appliances and estimates are separate annotations, never stack components. */
export function detailSeries(meters) {
  return annotationSeries(meters, { lights: t('energie.lumieres') });
}

/** The share of an hour starting at `start` (ms) spent off-peak, from the
 *  windows learnt off the meter (minutes of the day, `{from, to}`). */
export function offPeakShare(start, windows) {
  if (!windows?.length) return 0;
  const d = new Date(start);
  const m0 = d.getHours() * 60 + d.getMinutes();
  let inside = 0;
  for (let m = m0; m < m0 + 60; m++) {
    const t = m % 1440;
    if (windows.some((w) => (w.from < w.to ? t >= w.from && t < w.to : t >= w.from || t < w.to))) inside++;
  }
  return inside / 60;
}
