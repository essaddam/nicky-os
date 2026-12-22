import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { counters, sample } from './storage-c2-cgroup.mjs';

test('reject missing or malformed counters', () => {
  assert.deepEqual(counters('anon 1024\nfile 2048\n'), { anon: 1024, file: 2048 });
  assert.throws(() => counters('anon NaN'));
  assert.throws(() => counters('anon -1'));
});

test('read explicit cgroup anon/file/swap/total peak from a fictional fixture', () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'moli-cgroup-fixture-'));
  try {
    const files = { 'memory.stat': 'anon 1024\nfile 2048\n', 'memory.current': '4096',
      'memory.peak': '8192', 'memory.swap.current': '0', 'memory.events': 'oom 0\noom_kill 0\n',
      'cpu.stat': 'usage_usec 1234\nnr_throttled 2\n' };
    for (const [name, data] of Object.entries(files)) fs.writeFileSync(path.join(root, name), data);
    const row = sample(root);
    assert.equal(row.anon, 1024); assert.equal(row.file, 2048);
    assert.equal(row.memoryPeak, 8192); assert.equal(row.swap, 0);
    assert.equal(row.cpu.usage_usec, 1234);
    fs.writeFileSync(path.join(root, 'memory.stat'), 'file 2048');
    assert.throws(() => sample(root));
  } finally { fs.rmSync(root, { recursive: true }); }
});
