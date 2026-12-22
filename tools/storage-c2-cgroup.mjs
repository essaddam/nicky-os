// Future Linux collector, run outside the measured cgroup in the daemon VM.
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { setTimeout as sleep } from 'node:timers/promises';

export function counters(text) {
  return Object.fromEntries(text.trim().split('\n').map(line => {
    const [key, raw] = line.trim().split(/\s+/);
    const value = Number(raw);
    if (!key || !Number.isSafeInteger(value) || value < 0) throw Error('invalid cgroup counter');
    return [key, value];
  }));
}

function read(root, name) { return fs.readFileSync(path.join(root, name), 'utf8').trim(); }
function number(root, name) {
  const value = Number(read(root, name));
  if (!Number.isSafeInteger(value) || value < 0) throw Error(`invalid ${name}`);
  return value;
}

export function sample(root) {
  const stat = counters(read(root, 'memory.stat'));
  if (!Number.isSafeInteger(stat.anon) || !Number.isSafeInteger(stat.file)) throw Error('anon/file unavailable');
  return { monotonicNs: process.hrtime.bigint().toString(), memoryCurrent: number(root, 'memory.current'),
    memoryPeak: number(root, 'memory.peak'), anon: stat.anon, file: stat.file,
    swap: number(root, 'memory.swap.current'), events: counters(read(root, 'memory.events')),
    cpu: counters(read(root, 'cpu.stat')) };
}

function startTime(pid) {
  const value = fs.readFileSync(`/proc/${pid}/stat`, 'utf8').split(') ').slice(1).join(') ').split(' ')[19];
  if (!/^[0-9]+$/.test(value ?? '')) throw Error('process start time unavailable');
  return value;
}

async function main() {
  const [pidText, secondsText, output] = process.argv.slice(2);
  const pid = Number(pidText), seconds = Number(secondsText);
  if (!/^[1-9][0-9]*$/.test(pidText ?? '') || !Number.isSafeInteger(pid) ||
      !Number.isInteger(seconds) || seconds < 1 || seconds > 1800 || !output) {
    throw Error('usage: storage-c2-cgroup.mjs VM_PID SECONDS(1..1800) NEW_OUTPUT.jsonl');
  }
  const group = fs.readFileSync(`/proc/${pid}/cgroup`, 'utf8').split('\n').find(line => line.startsWith('0::/'))?.slice(3);
  if (!group || group === '/') throw Error('expected a non-root cgroup v2');
  const root = path.resolve('/host-cgroup', '.' + group);
  if (!root.startsWith('/host-cgroup/')) throw Error('invalid cgroup path');
  const [quota, period] = read(root, 'cpu.max').split(/\s+/).map(Number);
  if (quota !== period || !Number.isFinite(quota) || quota <= 0 ||
      number(root, 'memory.max') !== 134217728 || number(root, 'memory.swap.max') !== 0) {
    throw Error('expected exactly one CPU, 128 MiB and swap disabled');
  }
  const identity = startTime(pid);
  const fd = fs.openSync(output, 'wx');
  const emit = value => fs.writeSync(fd, JSON.stringify(value) + '\n');
  const started = process.hrtime.bigint();
  let sampledAnonMax = 0, count = 0;
  try {
    emit({ kind: 'header', pid, startTime: identity, group, quota, period,
      memoryMax: 134217728, swapMax: 0, intervalMs: 100,
      scope: 'memory.peak is the kernel total peak; anon maximum is sampled, not an exact peak' });
    while (process.hrtime.bigint() - started < BigInt(seconds) * 1000000000n) {
      if (startTime(pid) !== identity) throw Error('PID identity changed');
      const row = sample(root);
      sampledAnonMax = Math.max(sampledAnonMax, row.anon);
      emit({ kind: 'sample', ...row }); count++;
      await sleep(100);
    }
    emit({ kind: 'bounded_collection_end', count, sampledAnonMax,
      elapsedNs: (process.hrtime.bigint() - started).toString(), processEnd: 'unknown; controller must reap and inspect the core' });
  } catch (error) {
    emit({ kind: 'INCOMPLETE', error: String(error), count, sampledAnonMax });
    throw error;
  } finally { fs.fsyncSync(fd); fs.closeSync(fd); }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main().catch(error => { console.error(String(error)); process.exitCode = 1; });
}
