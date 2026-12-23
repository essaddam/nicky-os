import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { storageLines, retentionLines } from './storage.js';

const fmt = { num: String, when: String };
const keys = (lines) => lines.map((l) => l.key);
const catalog = (lang) => JSON.parse(readFileSync(new URL(`../../../../../shared/locales/${lang}/systeme.json`, import.meta.url)));

test('a count that failed is said unavailable, never zero', () => {
  // What /api/system answers when the history table cannot be read.
  const facts = { db_bytes: 4096, wal_bytes: 0, batches_written: 3, batches_failed: 1, rows_merged: 0, rows_dropped: 0, last_error: null, last_prune: null, volume_error: 'database: no such table: samples' };
  const lines = storageLines('history', facts, fmt);
  assert.equal(lines[0].key, 'systeme.stockage.indisponible');
  assert.ok(lines[0].alert);
  assert.ok(!keys(lines).includes('systeme.stockage.lignes_24h'));
  assert.deepEqual(lines[1].params, { ok: '3', failed: '1' });
});

test('missing counters say nothing rather than « 0 en erreur »', () => {
  const lines = storageLines('history', { db_bytes: 4096 }, fmt);
  assert.deepEqual(keys(lines), []);
});

test('a healthy history and energy', () => {
  const history = storageLines('history', { rows_24h: 12, query_ms: 1.5, batches_written: 4, batches_failed: 0, rows_merged: 2, rows_dropped: 0, last_prune: { at: 1, ms: 3, rows: 7 }, last_error: [5, 'disk full'], volume_error: null }, fmt);
  assert.deepEqual(keys(history), ['systeme.stockage.lignes_24h', 'systeme.stockage.lots', 'systeme.stockage.sature', 'systeme.stockage.purge', 'systeme.stockage.erreur']);
  const energy = storageLines('energy', { rows_24h: 48, query_ms: 0.1, writes_ok: 9, writes_failed: 0, last_error: null, volume_error: null }, fmt);
  assert.deepEqual(keys(energy), ['systeme.stockage.lignes_24h', 'systeme.stockage.releves']);
});

test('the recent storage says what stops the export, then how full its buffer is', () => {
  const counters = { pending_operations: 1200, pending_bytes: 50, max_bytes: 200, warning: false };
  const healthy = storageLines('recent', { error: null, archive: { last_success: 1, last_error: null }, export: counters }, fmt);
  assert.deepEqual(keys(healthy), ['systeme.stockage.archive']);
  assert.deepEqual(healthy[0].params, { count: 1200, n: '1200', part: '25' });
  assert.ok(!healthy[0].alert);
  // Refused by the archive, and nearly full: said before the recording stops.
  const stuck = storageLines('recent', { archive: { last_error: 'refused' }, export: { ...counters, pending_bytes: 170, warning: true } }, fmt);
  assert.deepEqual(keys(stuck), ['systeme.stockage.recent', 'systeme.stockage.archive', 'systeme.stockage.archive_pleine']);
  assert.ok(stuck.every((l) => l.alert));
  // Nothing connected: nothing will ever empty it.
  const alone = storageLines('recent', { archive: null, export: counters }, fmt);
  assert.deepEqual(keys(alone), ['systeme.stockage.archive', 'systeme.stockage.sans_archive', 'systeme.stockage.archive_pleine']);
  // Several reasons share one line: the page lists the lines by key.
  const both = storageLines('recent', { error: 'a.', archive: { last_error: 'b.' }, diagnostic_error: 'a.' }, fmt);
  assert.deepEqual(both.map((l) => l.params.message), ['a. b.']);
  // Unusable file: the reason alone, no invented figure.
  assert.deepEqual(keys(storageLines('recent', { error: 'stopped', archive: null }, fmt)), ['systeme.stockage.recent']);
});

test('every line is worded in French and in English', () => {
  const all = [
    ...storageLines('recent', { error: 'x', archive: null, export: { pending_operations: 1, pending_bytes: 1, max_bytes: 1, warning: true } }, fmt),
    ...storageLines('history', { volume_error: 'x', batches_written: 1, batches_failed: 0, rows_dropped: 1, last_prune: null, last_error: [1, 'x'] }, fmt),
    ...storageLines('history', { rows_24h: 1, query_ms: 1, last_prune: { at: 1, ms: 1, rows: 1 } }, fmt),
    ...storageLines('energy', { writes_ok: 1, writes_failed: 0 }, fmt),
  ];
  for (const lang of ['fr', 'en']) {
    const words = catalog(lang);
    for (const l of all) {
      for (const key of [l.key, l.note?.key].filter(Boolean)) {
        assert.ok(words[key] ?? words[`${key}_other`], `${lang}: ${key}`);
      }
    }
  }
});

test('the retention says each duration, and what a reduction would delete', () => {
  const policies = {
    filter: { exclude: ['z2m:*/linkquality'], include: ['z2m:bureau/linkquality'] },
    configured: { days: 30, families: { diagnostic: 3, climate: 90 }, points: [['z2m:cave/temperature', 365]] },
    last_validation: null,
    reduction: { at: 5, fingerprint: 'f', points: 2, rows: 1200, from: 10, to: 20, top: [] },
  };
  const lines = retentionLines(policies, fmt);
  assert.deepEqual(keys(lines), [
    'systeme.conservation.general',
    'systeme.conservation.famille',
    'systeme.conservation.famille',
    'systeme.conservation.regles',
    'systeme.conservation.exclus',
    'systeme.conservation.inclus',
    'systeme.conservation.reduction',
  ]);
  assert.equal(lines[5].params.list, 'z2m:bureau/linkquality');
  assert.equal(lines[1].params.family.key, 'systeme.conservation.familles.climate');
  assert.deepEqual(lines[6].params, { count: 1200, n: '1200', points: '2', from: '10', to: '20' });
  assert.ok(lines[6].alert);
  // Suspended purges: what resuming them deletes, in its own words.
  const resume = retentionLines({ ...policies, reduction: { ...policies.reduction, resume: true } }, fmt);
  assert.equal(resume.at(-1).key, 'systeme.conservation.reprise');
  const resumeEmpty = retentionLines({ ...policies, reduction: { ...policies.reduction, resume: true, rows: 0 } }, fmt);
  assert.equal(resumeEmpty.at(-1).key, 'systeme.conservation.reprise_vide');
  for (const lang of ['fr', 'en']) {
    const words = catalog(lang);
    for (const key of ['systeme.conservation.reprise_other', 'systeme.conservation.reprise_vide']) assert.ok(words[key], `${lang}: ${key}`);
  }
  // Nothing configured: the general duration only, nothing waiting.
  const plain = retentionLines({ filter: { exclude: [], include: [] }, configured: { days: 30, families: {}, points: [] }, reduction: null }, fmt);
  assert.deepEqual(keys(plain), ['systeme.conservation.general']);
  // Every key exists in both languages, plurals included.
  for (const lang of ['fr', 'en']) {
    const words = catalog(lang);
    for (const l of lines) assert.ok(words[l.key] ?? words[`${l.key}_other`], `${lang}: ${l.key}`);
    assert.ok(words['systeme.conservation.changee'], `${lang}: changee`);
  }
});
