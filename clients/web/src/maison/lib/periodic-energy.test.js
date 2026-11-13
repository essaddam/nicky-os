import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { periodicStatus, periodicQuantity, periodicDate } from './periodic-energy.js';
import * as periodic from './periodic-energy.js';

test('absence and an observed zero remain different, including unavailable source', () => {
  assert.equal(periodicQuantity(null), null);
  assert.equal(periodicQuantity({ kwh: null }), null);
  assert.equal(periodicQuantity({ kwh: 0, partial: true }), 0);
  assert.equal(periodicQuantity({ kwh: Infinity }), null);
  const row = { status: 'unavailable', current: { kwh: 1.5 } };
  assert.equal(periodicQuantity(row.current), 1.5);
  assert.equal(periodicStatus(row.status), 'energie.periodic.status.unavailable');
});
test('dates use server windows across DST and react to locale at each call', () => {
  const start = Date.parse('2026-10-24T22:00:00Z');
  const end = Date.parse('2026-10-25T23:00:00Z');
  assert.equal(end - start, 25 * 3600000);
  assert.match(periodicDate(start, 'Europe/Paris', 'fr-FR'), /25\/10\/2026/);
  assert.match(periodicDate(end, 'Europe/Paris', 'fr-FR'), /26\/10\/2026/);
  assert.notEqual(periodicDate(start, 'Europe/Paris', 'fr-FR'), periodicDate(start, 'Europe/Paris', 'en-US'));
  assert.equal(periodicDate(null, 'UTC', 'en'), '—');
});
test('all DTO states have translated labels and unknown state fails closed', () => {
  const fr = JSON.parse(readFileSync(new URL('../../../../../shared/locales/fr/energie.json', import.meta.url)));
  const en = JSON.parse(readFileSync(new URL('../../../../../shared/locales/en/energie.json', import.meta.url)));
  for (const status of ['initializing', 'ready', 'unavailable', 'missing', 'invalid_source', 'invalid_sample', 'out_of_order', 'conflict', 'future', 'suspect', 'discontinuity', 'binding_changed', 'storage_error', 'limit', 'unknown']) {
    assert.equal(typeof fr[periodicStatus(status)], 'string');
    assert.equal(typeof en[periodicStatus(status)], 'string');
  }
});

// Synthetic DTOs follow the accepted Rust/API schema; these are not live captures.
const pricing = (overrides = {}) => ({
  currency: 'EUR', configured_price: 0.2, applied_price: 0.2,
  applied_at: Date.parse('2026-10-25T10:00:00Z'), armed_at: Date.parse('2026-10-25T09:00:00Z'),
  pending: false, status: 'ready', source: 'config', ...overrides,
});
const observed = (overrides = {}) => ({
  from: Date.parse('2026-10-24T22:00:00Z'), to: Date.parse('2026-10-25T23:00:00Z'),
  kwh: 0.5, cost: 0.1, cost_status: 'known', partial: true, allocation_estimated: true,
  ...overrides,
});
const words = (language) => JSON.parse(readFileSync(new URL(`../../../../../shared/locales/${language}/energie.json`, import.meta.url)));

test('owned periodic delta zero and explicit gap never fall back to an index', () => {
  const at = Date.parse('2026-11-09T12:00:00Z');
  const zero = periodic.periodicObservation({ source: 'delta', last_delta_kwh: 0, source_kwh: 100, consumed_at: at });
  assert.equal(zero.value, 0);
  assert.equal(zero.labelKey, 'energie.periodic.source_delta');
  assert.equal(zero.timestamp, at);
  const gap = periodic.periodicObservation({ source: 'delta', last_delta_kwh: null, source_kwh: 100, consumed_at: at });
  assert.equal(gap.value, null, 'an old cumulative cache cannot fill a delta gap');
  assert.equal(periodic.periodicObservation({ source: 'unknown', source_kwh: 100 }).value, null);
  assert.equal(periodic.periodicObservation({ source: null, source_kwh: 100 }).value, null);
});

test('owned periodic legacy observation and adjusted net remain separate facts', () => {
  const counter = { source_kwh: 100.5, consumed_at: Date.parse('2026-11-09T12:00:00Z') };
  const last = periodic.periodicObservation(counter);
  assert.equal(last.value, 100.5);
  assert.equal(last.labelKey, 'energie.periodic.source_cumulative');
  const window = observed({ consumed_kwh: 0.5, correction_kwh: 0.1, kwh: 0.6, adjusted: true, cost: null, cost_status: 'unknown' });
  assert.equal(periodic.periodicQuantity(window), 0.6, 'the displayed quantity is the server net, not its source index');
  assert.equal(periodic.periodicCost(window, pricing()), null);
  for (const language of ['fr', 'en']) {
    for (const key of [last.labelKey, 'energie.periodic.source_delta', 'energie.periodic.source_unknown', 'energie.periodic.adjusted']) {
      assert.equal(typeof words(language)[key], 'string');
      assert.ok(words(language)[key].length > 0);
    }
  }
});

test('monetary statuses stay separate from source errors', () => {
  assert.equal(periodicStatus('pending', 'pricing'), 'energie.periodic.pricing.status.pending');
  assert.equal(periodicStatus('overflow', 'pricing'), 'energie.periodic.pricing.status.overflow');
  assert.equal(periodicStatus('overflow'), 'energie.periodic.status.storage_error');
  assert.equal(periodicStatus('ready'), 'energie.periodic.status.ready');
  assert.equal(periodicStatus('unknown', 'pricing'), 'energie.periodic.pricing.status.storage_error');
});

test('a cost needs server proof, an observed quantity and its own currency', () => {
  const p = pricing();
  assert.equal(periodic.periodicCost(observed(), p), 0.1);
  for (const window of [null, observed({ kwh: null }), observed({ cost: null }),
    observed({ cost_status: 'unknown' }), observed({ cost_status: 'absent' }),
    observed({ cost: Infinity }), observed({ cost: -1 }), { kwh: 0.5 }]) {
    assert.equal(periodic.periodicCost(window, p), null);
  }
  assert.equal(periodic.periodicCost(observed(), undefined), null);
  assert.equal(periodic.periodicCost(observed(), pricing({ currency: null })), null);
  assert.equal(periodic.periodicCost(observed(), pricing({ currency: '' })), null);
  assert.equal(periodic.periodicCost(observed(), pricing({ currency: 'EUR\n' })), null);
});

test('a configured free price is a known zero, an unpriced observed zero is not', () => {
  const free = pricing({ configured_price: 0, applied_price: 0 });
  assert.equal(periodic.periodicCost(observed({ kwh: 0, cost: 0 }), free), 0);
  assert.equal(periodic.periodicPricing({ pricing: free }).appliedPrice, 0);
  assert.equal(periodic.periodicCostStatus(observed({ kwh: 0, cost: 0 }), free), 'energie.periodic.cost.known');
  const unknown = observed({ kwh: 0, cost: 0, cost_status: 'unknown' });
  assert.equal(periodic.periodicCost(unknown, pricing({ configured_price: null, applied_price: null, status: 'unconfigured' })), null);
  assert.equal(periodic.periodicCostStatus(unknown, free), 'energie.periodic.cost.unknown');
  assert.equal(periodic.periodicCost(observed({ kwh: null, cost: 0 }), free), null);
});

test('historical entry currency survives a changed summary currency and source outage', () => {
  const row = { status: 'unavailable', source_available: false, pricing: pricing(), current: observed() };
  const summary = { currency: 'USD', periodic: [row] };
  const view = periodic.periodicPricing(summary.periodic[0]);
  const amount = periodic.periodicCost(row.current, row.pricing);
  assert.equal(view.currency, 'EUR');
  assert.equal(amount, 0.1);
  assert.match(periodic.periodicMoney(amount, view.currency, 'fr-FR'), /EUR/);
  assert.doesNotMatch(periodic.periodicMoney(amount, view.currency, 'fr-FR'), /USD/);
  assert.equal(periodicQuantity(row.current), 0.5);
});

test('pending changes keep configured and last applied prices distinct without repricing', () => {
  const info = pricing({ status: 'pending', pending: true, configured_price: 0.4 });
  const view = periodic.periodicPricing({ pricing: info });
  assert.equal(view.configuredPrice, 0.4);
  assert.equal(view.appliedPrice, 0.2);
  assert.equal(view.pending, true);
  assert.equal(view.appliedAt, info.applied_at);
  assert.equal(view.statusKey, 'energie.periodic.pricing.status.pending');
  // The backend amount wins even if it differs from current price times kWh.
  assert.equal(periodic.periodicCost(observed({ cost: 0.123 }), info), 0.123);
  const removed = periodic.periodicPricing({ pricing: pricing({ status: 'pending', pending: true, configured_price: null }) });
  assert.equal(removed.configuredPrice, null);
  assert.equal(removed.appliedPrice, 0.2);
});

test('monetary failure preserves observed energy and previous proven costs', () => {
  for (const status of ['currency_mismatch', 'invalid_currency', 'overflow', 'integrity_error', 'storage_error']) {
    const info = pricing({ status, pending: status === 'currency_mismatch', configured_price: 0.3 });
    const row = { pricing: info, current: observed({ cost: null, cost_status: 'unknown' }), previous: observed({ cost: 0.25 }) };
    const view = periodic.periodicPricing(row);
    assert.equal(view.configuredPrice, null, 'an incompatible desired price cannot be labelled with the registry currency');
    assert.equal(periodicQuantity(row.current), 0.5);
    assert.equal(periodic.periodicCost(row.current, info), null);
    assert.equal(periodic.periodicCost(row.previous, info), 0.25);
    assert.equal(view.statusKey, `energie.periodic.pricing.status.${status}`);
  }
});

test('partial periods and approximate allocation do not invent monetary coverage', () => {
  const p = pricing();
  assert.equal(periodic.periodicCost(observed({ partial: true, allocation_estimated: true }), p), 0.1);
  assert.equal(periodic.periodicCostStatus(observed({ partial: true }), p), 'energie.periodic.cost.known');
  assert.equal(periodic.periodicCostStatus(observed({ partial: false, cost_status: 'unknown' }), p), 'energie.periodic.cost.unknown');
  assert.equal(periodic.periodicCostStatus(observed({ kwh: null, cost: null, cost_status: 'absent' }), p), 'energie.periodic.cost.absent');
  assert.equal(periodic.periodicCostStatus(observed({ kwh: null, cost: null, cost_status: 'invalid' }), p), 'energie.periodic.cost.invalid');
});

test('old or malformed DTOs stay readable without a zero or a guessed price', () => {
  const view = periodic.periodicPricing({ current: { kwh: 1.5 } });
  assert.equal(view.currency, null);
  assert.equal(view.configuredPrice, null);
  assert.equal(view.appliedPrice, null);
  assert.equal(view.appliedAt, null);
  assert.equal(view.statusKey, 'energie.periodic.pricing.status.storage_error');
  assert.equal(periodic.periodicCostStatus({ kwh: 1.5 }, undefined), 'energie.periodic.cost.unknown');
  assert.equal(periodicQuantity({ kwh: 1.5 }), 1.5);
  assert.equal(periodic.periodicPricing({ pricing: pricing({ applied_at: 'today', applied_price: NaN }) }).appliedAt, null);
  assert.equal(periodic.periodicPricing({ pricing: pricing({ applied_price: NaN }) }).appliedPrice, null);
});

test('money and fixed-price formatting react to French and English at each call', () => {
  const fr = periodic.periodicMoney(1234.5, 'EUR', 'fr-FR');
  const en = periodic.periodicMoney(1234.5, 'EUR', 'en-US');
  assert.match(fr, /1[\s\u202f]234,50 EUR/);
  assert.match(en, /1,234\.50 EUR/);
  assert.notEqual(fr, en);
  assert.match(periodic.periodicMoney(0, '€', 'fr-FR'), /0,00 €/);
  assert.match(periodic.periodicPrice(0.123456, 'EUR', 'fr-FR'), /0,123456 EUR/);
  assert.match(periodic.periodicPrice(0.123456, 'EUR', 'en-US'), /0\.123456 EUR/);
  assert.equal(periodic.periodicMoney(null, 'EUR', 'fr-FR'), '—');
  assert.equal(periodic.periodicMoney(Infinity, 'EUR', 'en'), '—');
  assert.equal(periodic.periodicMoney(0.1, null, 'en'), '—');
  assert.ok(periodic.periodicPrice(1e308, 'EUR', 'fr-FR').length < 64, 'large finite prices must not overflow the table');
});

test('monetary explanations and coverage labels are translated without raw state codes', () => {
  const fr = words('fr');
  const en = words('en');
  for (const status of ['ready', 'pending', 'unconfigured', 'invalid_currency', 'currency_mismatch', 'overflow', 'integrity_error', 'storage_error', 'unknown']) {
    const key = periodicStatus(status, 'pricing');
    assert.equal(typeof fr[key], 'string');
    assert.equal(typeof en[key], 'string');
    assert.notEqual(fr[key], key);
    assert.notEqual(en[key], key);
  }
  for (const kind of ['known', 'unknown', 'absent', 'invalid']) {
    assert.equal(typeof fr[`energie.periodic.cost.${kind}`], 'string');
    assert.equal(typeof en[`energie.periodic.cost.${kind}`], 'string');
  }
  assert.match(fr[periodicStatus('pending', 'pricing')], /prochain relevé valide/);
  assert.match(en[periodicStatus('pending', 'pricing')], /next valid reading/);
  assert.match(fr[periodicStatus('unconfigured', 'pricing')], /prix fixe/);
  assert.notEqual(fr[periodicStatus('currency_mismatch', 'pricing')], en[periodicStatus('currency_mismatch', 'pricing')]);
});
