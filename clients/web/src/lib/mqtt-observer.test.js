import test from 'node:test';
import assert from 'node:assert/strict';
import { EventEmitter } from 'node:events';
import { createObserver } from './mqtt-observer.js';
class Client extends EventEmitter { sent = []; ended = false; subscribe(topics, options, done) { this.topics = topics; done(); } publish(...args) { this.sent.push(args); } end() { this.ended = true; } }
const bytes = value => new TextEncoder().encode(JSON.stringify(value));
test('T06/T15 no order replay or command after socket close', async () => {
  const client = new Client(); const observer = createObserver({ connect: () => client });
  await observer.start({ enabled: true, modules: ['one'] }, 'ws://fixture.invalid');
  observer.accept('moli/v1/session', bytes({ v: 1, session: 'session', epoch: 'epoch', req: 'moli/v1/req/session' }));
  assert.equal(client.sent.length, 1); assert.equal(JSON.parse(client.sent[0][1]).kind, 'snapshot');
  observer.close(); assert.throws(() => observer.request('one:heater/on', true)); assert.equal(client.sent.length, 1);
});
test('T08 an old catalogue or out-of-scope official value closes the observer', async () => {
  const client = new Client(); const observer = createObserver({ connect: () => client });
  await observer.start({ enabled: true, modules: ['one'] }, 'ws://fixture.invalid');
  observer.accept('moli/v1/val/other', bytes({ v: 1, point: 'other:device/on', value: true, stamp: { module: 'other', generation: 'old', catalogue: 1 }, rank: 1 }));
  assert.equal(client.ended, true);
});
test('T09 disabled or already closed observers construct no MQTT client', async () => {
  let created = 0; const observer = createObserver({ connect: () => { created++; return new Client(); } });
  await assert.rejects(observer.start({ enabled: false, modules: [] }, 'ws://fixture.invalid'));
  observer.close(); await assert.rejects(observer.start({ enabled: true, modules: ['one'] }, 'ws://fixture.invalid'));
  assert.equal(created, 0);
});
test('T08 a value waits for its matching catalogue before reaching the view', async () => {
  const client = new Client(); let state; const observer = createObserver({ connect: () => client, onChange: next => { state = next; } });
  await observer.start({ enabled: true, modules: ['one'] }, 'ws://fixture.invalid');
  observer.accept('moli/v1/val/one', bytes({ v: 1, point: 'one:device/on', value: true, rank: 1, stamp: { module: 'one', generation: 'generation', catalogue: 1 } }));
  assert.equal(state, undefined);
  const description = bytes({ devices: [{ id: 'one:device', instance: 'one', points: [{ key: 'on', access: { read: true, write: true } }] }], catalogues: [] });
  observer.accept('moli/v1/meta/one', bytes({ v: 1, kind: 'describe', module: 'one', generation: 'generation', catalogue: 1, index: 0, total: 1, b64: Buffer.from(description).toString('base64') }));
  assert.equal(state.values.length, 1); assert.equal(state.values[0].value, true); assert.equal(client.ended, false); observer.close();
});

test('une issue future reste incertaine et ne prétend pas que rien est parti', async () => {
  const client = new Client(); let state;
  const observer = createObserver({ connect: () => client, onChange: next => { state = next; } });
  await observer.start({ enabled: true, modules: ['one'] }, 'ws://fixture.invalid');
  observer.accept('moli/v1/session', bytes({ v: 1, session: 'session', epoch: 'epoch', req: 'moli/v1/req/session' }));
  observer.accept('moli/v1/res/session', bytes({ v: 1, request_id: 'future', epoch: 'epoch', status: 'future_status', sent: false, state_confirmed: true, extension: 'ignored' }));
  assert.equal(state.results[0].status, 'incertain');
  assert.equal(state.results[0].sent, null);
  assert.equal(state.results[0].state_confirmed, false);
  observer.close();
});
test('deux occurrences identiques sont livrées sans devenir une valeur présente', async () => {
  const client = new Client(); let state; const events = [];
  const observer = createObserver({ connect: () => client, onChange: next => { state = next; }, onEvent: event => events.push(event) });
  await observer.start({ enabled: true, modules: ['one'] }, 'ws://fixture.invalid');
  const description = bytes({ devices: [{ id: 'one:device', instance: 'one', points: [{ key: 'press', kind: { type: 'button' }, access: { read: true, write: false } }] }], catalogues: [] });
  observer.accept('moli/v1/meta/one', bytes({ v: 1, kind: 'describe', module: 'one', generation: 'generation', catalogue: 3, index: 0, total: 1, b64: Buffer.from(description).toString('base64') }));
  for (const rank of [1, 2]) observer.accept('moli/v1/evt/one', bytes({ v: 1, point: 'one:device/press', value: null, rank, stamp: { module: 'one', generation: 'generation', catalogue: 3 } }));
  assert.equal(events.length, 2);
  assert.equal(state.values.length, 0);
  assert.equal(client.ended, false);
  observer.close();
});
