import test from 'node:test';
import assert from 'node:assert/strict';
import { ESTIMATE_MAX_AGE_MS, meterPower, sumKnown, percentage, liveBreakdown, historyBreakdown,
  measuredSeries, annotationSeries, chartBuckets, chartSummary, tariffBreakdown } from './energy-breakdown.js';

const NOW = 2_000_000;
const labels = { rest: 'Remainder', lights: 'Estimated lights' };
const meters = [
  { id: 'whole', name: 'Whole', role: 'total', point: 'synthetic:whole/value', power: 'synthetic:whole/power', power_w: 100 },
  { id: 'circuit', name: 'Circuit', role: 'circuit', point: 'synthetic:circuit/value', power: 'synthetic:circuit/power', power_w: 20 },
  { id: 'lamp', name: 'Lamp', role: 'appliance', point: 'synthetic:lamp/on', estimated: true, power_w: 5, power_ts: NOW },
];
const devices = {
  'synthetic:whole': { online: true, state: { power: { value: 100 } } },
  'synthetic:circuit': { online: true, state: { power: { value: 20 } } },
  'synthetic:lamp': { online: true, model: 'LED1649C5', state: { on: { value: true }, power: { value: 500 } } },
};
const amounts = { whole: { kwh: 100, cost: 20 }, circuit: { kwh: 20, cost: 4 }, lamp: { kwh: 5, cost: 1 } };

test('unavailable estimates never fall back to stale Hub values or become zero percent', () => {
  const offline = structuredClone(devices); offline['synthetic:lamp'].online = false;
  const missing = { ...meters[2], power_w: null, power_ts: null, power: 'synthetic:lamp/power' };
  assert.equal(meterPower(meters[2], offline, NOW), null);
  assert.equal(meterPower(missing, devices, NOW), null);
  const rows = liveBreakdown({ meters }, offline, NOW, labels).rows;
  assert.equal(rows.find((row) => row.id === '__lights').w, null);
  assert.equal(rows.find((row) => row.id === '__lights').percent, null);
});

test('expiration is half-open and recalculation never renews a source timestamp', () => {
  assert.equal(meterPower(meters[2], devices, NOW + ESTIMATE_MAX_AGE_MS - 1), 5);
  assert.equal(meterPower(meters[2], devices, NOW + ESTIMATE_MAX_AGE_MS), null);
  assert.equal(meterPower(meters[2], devices, NOW - 1), null);
  assert.equal(meters[2].power_ts, NOW);
});

test('a measured zero and an observed standby are values, absence is not', () => {
  const state = structuredClone(devices); state['synthetic:whole'].state.power.value = 0;
  assert.equal(meterPower(meters[0], state, NOW), 0);
  assert.equal(meterPower({ ...meters[2], power_w: 0.4 }, devices, NOW), 0.4);
  assert.equal(percentage(0, 100), 0);
  for (const value of [null, undefined, NaN, Infinity]) assert.equal(percentage(value, 100), null);
  assert.equal(percentage(5, 0), null);
  assert.equal(percentage(5, null), null);
});

test('100 measured, circuit 20 and estimate 5 leave measured rest 80 and total 100', () => {
  const live = liveBreakdown({ meters }, devices, NOW, labels);
  assert.equal(live.total, 100);
  assert.equal(live.rows.find((row) => row.rest).w, 80);
  assert.equal(live.rows.find((row) => row.id === '__lights').percent, 5);
  const history = historyBreakdown({ meters: amounts }, meters, labels);
  assert.equal(history.total.kwh, 100);
  assert.equal(history.rows.find((row) => row.rest).kwh, 80);
  assert.equal(history.rows.find((row) => row.rest).cost, 16);
  assert.equal(history.rows.find((row) => row.estimated).percent, null);
});

test('an estimate inside a circuit does not reduce the circuit or the rest', () => {
  const configured = meters.map((meter) => meter.id === 'lamp' ? { ...meter, within: 'circuit' } : meter);
  const live = liveBreakdown({ meters: configured }, devices, NOW, labels);
  const circuit = live.rows.find((row) => row.id === 'circuit');
  assert.equal(circuit.w, 20);
  assert.equal(circuit.subs[0].w, 5);
  const history = historyBreakdown({ meters: amounts }, configured, labels);
  assert.equal(history.rows.find((row) => row.id === 'circuit').kwh, 20);
  assert.equal(history.rows.find((row) => row.rest).kwh, 80);
});

test('an incomplete estimate group stays incomplete while individual history is retained', () => {
  const configured = [...meters, { ...meters[2], id: 'missing', point: 'synthetic:missing/on', power_w: null }];
  const live = liveBreakdown({ meters: configured }, devices, NOW, labels);
  assert.equal(live.rows.find((row) => row.estimated).w, null);
  const history = historyBreakdown({ meters: amounts }, configured, labels);
  const lights = history.rows.find((row) => row.estimated);
  assert.equal(lights.kwh, null);
  assert.equal(lights.cost, null);
  assert.equal(lights.percent, null);
  assert.equal(lights.subs.find((row) => row.id === 'lamp').kwh, 5);
  assert.equal(lights.subs.find((row) => row.id === 'missing').kwh, null);
});

test('a fixture requires every available member and never reconstructs power from their cache', () => {
  const state = structuredClone(devices);
  state['synthetic:fixture'] = { model: 'Luminaire', members: ['synthetic:lamp', 'synthetic:missing'] };
  const meter = { ...meters[2], point: 'synthetic:fixture/on' };
  assert.equal(meterPower(meter, state, NOW), null);
  state['synthetic:missing'] = { online: true };
  assert.equal(meterPower(meter, state, NOW), 5);
});

test('unknown cost is not reconstructed from another meter price', () => {
  const data = structuredClone(amounts); data.lamp.cost = null;
  const result = historyBreakdown({ meters: data }, meters, labels);
  assert.equal(result.rows.find((row) => row.estimated).cost, null);
  data.circuit.cost = null;
  assert.equal(historyBreakdown({ meters: data }, meters, labels).rows.find((row) => row.rest).cost, null);
  assert.equal(sumKnown([1, null]), null);
});

test('graphs stack measurements only and keep estimates as separate annotations', () => {
  const measured = measuredSeries(meters, labels);
  const detail = annotationSeries(meters, labels);
  const report = { meters, buckets: [{ start: 0, meters: amounts }] };
  const bars = chartBuckets(report, measured, detail);
  assert.equal(bars[0].kwh, 100);
  assert.equal(sumKnown(bars[0].parts.map((part) => part.a.kwh)), 100);
  assert.equal(bars[0].details[0].a.kwh, 5);
  const total = chartSummary(bars, measured, detail);
  assert.equal(total.kwh, 100);
  assert.equal(total.cost, 20);
  assert.equal(total.per.find((row) => row.s.estimated).kwh, 5);
});

test('history survives unavailable current power and missing buckets do not become zero', () => {
  const measured = measuredSeries(meters, labels); const detail = annotationSeries(meters, labels);
  const report = { meters, buckets: [{ start: 0, meters: amounts }, { start: 1, meters: {} }] };
  const bars = chartBuckets(report, measured, detail);
  assert.equal(bars[1].kwh, null);
  assert.equal(bars[1].details[0].a.kwh, null);
  const total = chartSummary(bars, measured, detail);
  assert.equal(total.kwh, 100);
  assert.equal(total.complete, false);
  assert.equal(total.per.find((row) => row.s.estimated).kwh, 5);
  assert.equal(total.cost, null);
});

test('tariff multiplication never turns absent amounts into zero or partial costs into complete costs', () => {
  const parts = measuredSeries(meters, labels);
  const split = tariffBreakdown([{ start: 0, meters: amounts }], parts, { from: 0, to: 1 }, () => 0.25);
  assert.equal(split.hc + split.hp, 100);
  assert.equal(split.hcCost + split.hpCost, 20);
  const missing = tariffBreakdown([{ start: 0, meters: {} }], parts, { from: 0, to: 1 }, () => 0.25);
  assert.equal(missing.complete, false);
  assert.equal(missing.hc, null);
  const data = structuredClone(amounts); data.circuit.cost = null;
  const unpriced = tariffBreakdown([{ start: 0, meters: data }], parts, { from: 0, to: 1 }, () => 0.25);
  assert.equal(unpriced.hcCost, null);
});

test('non-finite values and overflows stay unavailable', () => {
  assert.equal(sumKnown([Number.MAX_VALUE, Number.MAX_VALUE]), null);
  assert.equal(percentage(Infinity, 100), null);
  assert.equal(percentage(5, Infinity), null);
});

test('no measurement source means no measured zero or percentage', () => {
  const estimatedOnly = [meters[2]];
  const result = historyBreakdown({ meters: { lamp: amounts.lamp } }, estimatedOnly, labels);
  assert.equal(result.total.kwh, null);
  assert.equal(result.rows[0].percent, null);
  const live = liveBreakdown({ meters: estimatedOnly }, devices, NOW, labels);
  assert.equal(live.total, null);
  assert.equal(live.rows[0].percent, null);
});

test('missing circuits invalidate only their decomposition, not the measured total', () => {
  const data = { whole: amounts.whole, lamp: amounts.lamp };
  const history = historyBreakdown({ meters: data }, meters, labels);
  assert.equal(history.total.kwh, 100);
  assert.equal(history.rows.find((row) => row.rest).kwh, null);
  assert.equal(history.rows.find((row) => row.id === 'circuit').percent, null);
});

test('known individual history remains available when every group bucket is incomplete', () => {
  const configured = [...meters, { ...meters[2], id: 'missing' }];
  const measured = measuredSeries(configured, labels); const details = annotationSeries(configured, labels);
  const report = { meters: configured, buckets: [{ start: 0, meters: amounts }] };
  const summary = chartSummary(chartBuckets(report, measured, details), measured, details);
  const group = summary.per.find((row) => row.s.estimated);
  assert.equal(group.kwh, null);
  assert.equal(group.children.find((row) => row.s.id === 'lamp').kwh, 5);
  assert.equal(group.children.find((row) => row.s.id === 'missing').kwh, null);
});

test('a missing bucket and a numeric zero never produce the same chart totals', () => {
  const measured = measuredSeries(meters, labels);
  const known = { whole: { kwh: 0, cost: 0 }, circuit: { kwh: 0, cost: 0 } };
  const zero = chartSummary(chartBuckets({ meters, buckets: [{ start: 0, meters: known }] }, measured, []), measured, []);
  const missing = chartSummary(chartBuckets({ meters, buckets: [{ start: 0, meters: {} }] }, measured, []), measured, []);
  assert.equal(zero.kwh, 0); assert.equal(zero.cost, 0); assert.equal(zero.complete, true);
  assert.equal(missing.kwh, null); assert.equal(missing.cost, null); assert.equal(missing.complete, false);
});
