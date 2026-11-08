// Pure energy presentation: missing is null, appliances are annotations,
// and only measured sources determine totals, remainders and denominators.

// Same declared observation budget as moli-energy::meter::MAX_HOLD_MS.
export const ESTIMATE_MAX_AGE_MS = 15 * 60 * 1000;
const MAX_ESTIMATE_MEMBERS = 32;

export function finite(value) {
  return typeof value === 'number' && Number.isFinite(value) ? value : null;
}

export function quantity(value) {
  return finite(value) != null && value >= 0 ? value : null;
}

export function sumKnown(values) {
  if (values.some((value) => finite(value) == null)) return null;
  return finite(values.reduce((sum, value) => sum + value, 0));
}

export function observedSum(values) {
  const known = values.filter((value) => finite(value) != null);
  return { value: known.length ? sumKnown(known) : null, complete: values.length > 0 && known.length === values.length };
}

export function percentage(value, total, reliable = true) {
  if (!reliable || quantity(value) == null || quantity(total) == null || total <= 0 || value > total) return null;
  return finite((value / total) * 100);
}

function sourceAvailable(meter, devices) {
  const id = meter.point?.split('/')[0];
  const source = devices?.[id];
  if (!source || source.online === false) return false;
  if (source.model !== 'Luminaire') return source.online === true;
  const members = source.members ?? [];
  return Array.isArray(members) && members.length > 0 && members.length <= MAX_ESTIMATE_MEMBERS
    && new Set(members).size === members.length
    && members.every((member) => devices[member]?.online === true && devices[member]?.model !== 'Luminaire');
}

export function meterPower(meter, devices, now) {
  if (meter.estimated) {
    const ts = quantity(meter.power_ts);
    if (ts == null || quantity(now) == null || ts > now || now >= ts + ESTIMATE_MAX_AGE_MS || !sourceAvailable(meter, devices)) return null;
    // Never reconstruct an absent estimate from the Hub's cached value.
    return quantity(meter.power_w);
  }
  if (!meter.power) return quantity(meter.power_w);
  const [id, ...parts] = meter.power.split('/');
  const device = devices?.[id];
  if (!device || device.online === false) return null;
  const sample = device.state?.[parts.join('/')];
  return sample ? quantity(sample.value) : quantity(meter.power_w);
}

export function amountOf(amount) {
  const kwh = quantity(amount?.kwh);
  return { kwh, cost: kwh == null ? null : finite(amount?.cost) };
}

function sumAmounts(amounts) {
  const kwh = sumKnown(amounts.map((amount) => amount.kwh));
  return { kwh, cost: kwh == null ? null : sumKnown(amounts.map((amount) => amount.cost)) };
}

export function measuredAmount(meters, amounts) {
  const totalMeters = meters.filter((meter) => meter.role === 'total');
  const grids = meters.filter((meter) => meter.role === 'grid');
  const whole = totalMeters.length ? sumAmounts(totalMeters.map((meter) => amountOf(amounts?.[meter.id]))) : null;
  const billed = grids.length ? sumAmounts(grids.map((meter) => amountOf(amounts?.[meter.id]))) : null;
  if (whole?.kwh != null && billed?.kwh != null) return whole.kwh > billed.kwh ? whole : billed;
  if (whole?.kwh != null) return whole;
  if (billed?.kwh != null) return billed;
  if (totalMeters.length || grids.length) return { kwh: null, cost: null };
  const circuits = meters.filter((meter) => meter.role === 'circuit');
  return circuits.length ? sumAmounts(circuits.map((meter) => amountOf(amounts?.[meter.id]))) : { kwh: null, cost: null };
}

export function remainder(total, parts) {
  const sum = sumKnown(parts);
  if (quantity(total) == null || sum == null || sum > total) return null;
  return total - sum;
}

function restAmount(meters, amounts) {
  const total = measuredAmount(meters, amounts);
  const circuits = meters.filter((meter) => meter.role === 'circuit').map((meter) => amountOf(amounts?.[meter.id]));
  const kwh = remainder(total.kwh, circuits.map((amount) => amount.kwh));
  const cost = kwh == null ? null : remainder(total.cost, circuits.map((amount) => amount.cost));
  return { kwh, cost };
}

function childrenFor(meters, parent) {
  return meters.filter((meter) => meter.role === 'appliance' && (parent === '__lights'
    ? meter.estimated && !meter.within
    : (meter.within ?? '__rest') === parent && !(meter.estimated && !meter.within)));
}

function liveRow(meter, devices, now, total) {
  const w = meterPower(meter, devices, now);
  return { id: meter.id, name: meter.name, estimated: Boolean(meter.estimated), w, percent: percentage(w, total) };
}

export function liveBreakdown(summary, devices, now, labels) {
  const meters = summary?.meters ?? [];
  const circuits = meters.filter((meter) => meter.role === 'circuit').map((meter) => liveRow(meter, devices, now, null));
  const whole = meters.find((meter) => meter.role === 'total');
  const total = whole ? meterPower(whole, devices, now) : circuits.length ? sumKnown(circuits.map((row) => row.w)) : null;
  const rows = circuits.map((row) => ({ ...row, percent: percentage(row.w, total) }));
  if (whole) {
    const w = remainder(total, circuits.map((row) => row.w));
    rows.push({ id: '__rest', name: labels.rest, rest: true, w, percent: percentage(w, total) });
  }
  const lights = childrenFor(meters, '__lights');
  if (lights.length) {
    const w = sumKnown(lights.map((meter) => meterPower(meter, devices, now)));
    rows.push({ id: '__lights', name: labels.lights, estimated: true, w, percent: percentage(w, total) });
  }
  return { total, rows: rows.map((row) => ({ ...row, subs: childrenFor(meters, row.id).map((meter) => liveRow(meter, devices, now, total)) })) };
}

function historyRow(meter, amounts, total) {
  const amount = amountOf(amounts?.[meter.id]);
  return { id: meter.id, name: meter.name, estimated: Boolean(meter.estimated), ...amount,
    percent: percentage(amount.kwh, total, !meter.estimated), coverageUnknown: Boolean(meter.estimated) };
}

export function historyBreakdown(period, meters, labels) {
  const amounts = period?.meters;
  const total = measuredAmount(meters, amounts);
  const rows = meters.filter((meter) => meter.role === 'circuit').map((meter) => historyRow(meter, amounts, total.kwh));
  if (meters.some((meter) => meter.role === 'total' || meter.role === 'grid')) {
    const rest = restAmount(meters, amounts);
    rows.push({ id: '__rest', name: labels.rest, rest: true, ...rest, percent: percentage(rest.kwh, total.kwh) });
  }
  const lights = childrenFor(meters, '__lights');
  if (lights.length) rows.push({ id: '__lights', name: labels.lights, estimated: true, coverageUnknown: true,
    ...sumAmounts(lights.map((meter) => amountOf(amounts?.[meter.id]))), percent: null });
  return { total, rows: rows.map((row) => ({ ...row, subs: childrenFor(meters, row.id).map((meter) => historyRow(meter, amounts, total.kwh)) })) };
}

const PALETTE = ['#e9a23b', '#5b8def', '#3fae7c', '#c46ad8', '#e0705a', '#2fb3b8', '#8c7ae6', '#d4a373'];

function seriesFor(meter, index) {
  const amount = (bucket) => amountOf(bucket.meters?.[meter.id]);
  return { id: meter.id, name: meter.name, estimated: Boolean(meter.estimated), color: PALETTE[index % PALETTE.length], amount,
    kwh: (bucket) => amount(bucket).kwh, cost: (bucket) => amount(bucket).cost };
}

export function measuredSeries(meters, labels) {
  const series = meters.filter((meter) => meter.role === 'circuit').map(seriesFor);
  if (meters.some((meter) => meter.role === 'total' || meter.role === 'grid')) {
    const amount = (bucket) => restAmount(meters, bucket.meters);
    series.push({ id: '__rest', name: labels.rest, color: 'var(--surface-3)', rest: true, amount,
      kwh: (bucket) => amount(bucket).kwh, cost: (bucket) => amount(bucket).cost });
  }
  return series;
}

export function annotationSeries(meters, labels) {
  const appliances = meters.filter((meter) => meter.role === 'appliance');
  const series = appliances.filter((meter) => !meter.estimated).map(seriesFor);
  const lights = appliances.filter((meter) => meter.estimated);
  if (lights.length) {
    const amount = (bucket) => sumAmounts(lights.map((meter) => amountOf(bucket.meters?.[meter.id])));
    series.push({ id: '__lights', name: labels.lights, color: '#f2c94c', estimated: true, coverageUnknown: true, amount,
      kwh: (bucket) => amount(bucket).kwh, cost: (bucket) => amount(bucket).cost, members: lights.map(seriesFor) });
  }
  return series;
}

function rowAmount(bucket, series) {
  return series.amount ? series.amount(bucket) : amountOf(bucket.meters?.[series.id]);
}

export function selectedAmount(bucket, series) {
  return series.length ? sumAmounts(series.map((row) => rowAmount(bucket, row))) : { kwh: null, cost: null };
}

export function chartBuckets(report, series, details, totalOf = (bucket) => measuredAmount(report.meters ?? [], bucket.meters)) {
  return (report.buckets ?? []).map((bucket) => ({ start: bucket.start, source: bucket, ...totalOf(bucket),
    parts: series.map((s) => ({ s, a: rowAmount(bucket, s) })),
    details: details.map((s) => ({ s, a: rowAmount(bucket, s) })) }));
}

function seriesSummary(bars, series, field) {
  return series.map((s) => {
    const amounts = bars.map((bar) => bar[field].find((part) => part.s === s)?.a);
    const kwh = observedSum(amounts.map((amount) => amount?.kwh));
    const children = (s.members ?? []).map((member) => {
      const values = bars.map((bar) => rowAmount(bar.source, member));
      const observed = observedSum(values.map((amount) => amount.kwh));
      return { s: member, kwh: observed.value, complete: observed.complete,
        cost: observed.value == null ? null : sumKnown(values.map((amount) => amount.cost)) };
    });
    return { s, kwh: kwh.value, complete: kwh.complete, children,
      cost: kwh.value == null ? null : sumKnown(amounts.map((amount) => amount?.cost)) };
  });
}

export function chartSummary(bars, series, details) {
  const total = observedSum(bars.map((bar) => bar.kwh));
  return { kwh: total.value, complete: total.complete, cost: bars.length ? sumKnown(bars.map((bar) => bar.cost)) : null,
    per: [...seriesSummary(bars, series, 'parts'), ...seriesSummary(bars, details, 'details')] };
}

export function stackedParts(parts) {
  let base = 0;
  return parts.filter((part) => quantity(part.a.kwh) != null).flatMap((part) => {
    const top = finite(base + part.a.kwh);
    if (top == null) return [];
    const segment = { p: part, base, top };
    base = segment.top;
    return [segment];
  });
}

export function tariffBreakdown(buckets, parts, period, shareOf) {
  const selected = buckets.filter((bucket) => bucket.start >= period.from && bucket.start < period.to);
  const acc = parts.map((p) => ({ p, hc: 0, hp: 0, hcCost: 0, hpCost: 0, complete: selected.length > 0, priced: selected.length > 0 }));
  for (const bucket of selected) {
    const share = quantity(shareOf(bucket));
    for (const row of acc) {
      const amount = rowAmount(bucket, row.p);
      if (amount.kwh == null || share == null || share > 1) { row.complete = false; row.priced = false; continue; }
      row.hc += amount.kwh * share;
      row.hp += amount.kwh * (1 - share);
      if (amount.cost == null) row.priced = false;
      else { row.hcCost += amount.cost * share; row.hpCost += amount.cost * (1 - share); }
    }
  }
  const hc = sumKnown(acc.map((row) => row.hc));
  const hp = sumKnown(acc.map((row) => row.hp));
  const complete = acc.length > 0 && hc != null && hp != null && acc.every((row) => row.complete && finite(row.hc) != null && finite(row.hp) != null);
  const priced = complete && acc.every((row) => row.priced);
  return { acc, complete, hc: complete ? hc : null,
    hp: complete ? hp : null,
    hcCost: priced ? sumKnown(acc.map((row) => row.hcCost)) : null,
    hpCost: priced ? sumKnown(acc.map((row) => row.hpCost)) : null };
}
