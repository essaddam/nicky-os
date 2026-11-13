// Presentation only. Window boundaries and quantities come from the server.
const statuses = new Set(['initializing', 'ready', 'unavailable', 'missing', 'invalid_source', 'invalid_sample', 'out_of_order', 'conflict', 'future', 'suspect', 'discontinuity', 'binding_changed', 'storage_error', 'limit']);
const pricingStatuses = new Set(['ready', 'pending', 'unconfigured', 'invalid_currency', 'currency_mismatch', 'overflow', 'integrity_error', 'storage_error']);
export function periodicStatus(status, kind = 'source') {
  if (kind === 'pricing') return `energie.periodic.pricing.status.${pricingStatuses.has(status) ? status : 'storage_error'}`;
  return `energie.periodic.status.${statuses.has(status) ? status : 'storage_error'}`;
}
export function periodicQuantity(window) {
  return typeof window?.kwh === 'number' && Number.isFinite(window.kwh) ? window.kwh : null;
}
// Source kind is explicit. Only a legacy DTO without the field means index.
export function periodicObservation(counter) {
  const source = counter?.source === undefined ? 'cumulative' : counter.source;
  const supported = source === 'cumulative' || source === 'delta';
  const value = source === 'delta' ? counter?.last_delta_kwh : counter?.source_kwh;
  return {
    value: supported && typeof value === 'number' && Number.isFinite(value) && value >= 0 ? value : null,
    labelKey: `energie.periodic.source_${supported ? source : 'unknown'}`,
    timestamp: supported && Number.isSafeInteger(counter?.consumed_at) && counter.consumed_at >= 0 ? counter.consumed_at : null,
  };
}
export function periodicDate(timestamp, timezone, language) {
  if (!Number.isFinite(timestamp)) return '—';
  try {
    return new Intl.DateTimeFormat(language, { timeZone: timezone, dateStyle: 'short', timeStyle: 'short' }).format(new Date(timestamp));
  } catch {
    return '—';
  }
}

function amount(value) {
  return typeof value === 'number' && Number.isFinite(value) && value >= 0 ? (value === 0 ? 0 : value) : null;
}
function registryCurrency(value) {
  return typeof value === 'string' && value.length <= 64 && value.trim().length > 0 && new TextEncoder().encode(value).length <= 64 && !/\p{Cc}/u.test(value) ? value : null;
}

// A known server amount concerns the observed quantity, even in a partial
// period or with a currently offline source. No price multiplication here.
export function periodicCost(window, pricing) {
  if (window?.cost_status !== 'known' || periodicQuantity(window) == null || periodicQuantity(window) < 0 || registryCurrency(pricing?.currency) == null) return null;
  return amount(window.cost);
}
export function periodicCostStatus(window, pricing) {
  if (window?.cost_status === 'invalid') return 'energie.periodic.cost.invalid';
  if (periodicQuantity(window) == null) return 'energie.periodic.cost.absent';
  return periodicCost(window, pricing) == null ? 'energie.periodic.cost.unknown' : 'energie.periodic.cost.known';
}

export function periodicPricing(counter) {
  const info = counter?.pricing;
  const currency = registryCurrency(info?.currency);
  const supported = info?.source === 'config' && pricingStatuses.has(info.status);
  // currency is the registry's currency. The DTO does not expose the desired
  // currency: never label an incompatible configured coefficient with it.
  const comparable = supported && (info.status === 'ready' || info.status === 'pending');
  return {
    currency,
    statusKey: periodicStatus(info?.status, 'pricing'),
    pending: info?.pending === true,
    configuredPrice: currency && comparable ? amount(info.configured_price) : null,
    appliedPrice: currency && supported ? amount(info.applied_price) : null,
    appliedAt: Number.isSafeInteger(info?.applied_at) && info.applied_at >= 0 ? info.applied_at : null,
  };
}

function formatAmount(value, currency, language, precision) {
  const number = amount(value);
  const unit = registryCurrency(currency);
  if (number == null || unit == null) return '—';
  try {
    const notation = number >= 1e9 || (number > 0 && number < 1e-6) ? 'scientific' : 'standard';
    return `${new Intl.NumberFormat(language, { minimumFractionDigits: 2, maximumFractionDigits: precision, notation }).format(number)} ${unit}`;
  } catch {
    return '—';
  }
}
export function periodicMoney(value, currency, language) {
  return formatAmount(value, currency, language, 2);
}
export function periodicPrice(value, currency, language) {
  return formatAmount(value, currency, language, 6);
}
