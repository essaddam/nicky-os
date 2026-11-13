// Synthetic observer only. Reconnection is explicit; orders are never queued or replayed.
export function createObserver({ onChange = () => {}, onEvent = () => {}, connect: factory } = {}) {
  let client, session, epoch, requestTopic, closed = false, counter = 0;
  const modules = new Map(), values = new Map(), results = new Map();
  const notify = () => onChange({ connected: !!session && !closed, modules: [...modules.values()], values: [...values.values()], results: [...results.values()] });
  const fail = () => { if (closed) return; closed = true; session = undefined; client?.end(true); notify(); };
  function value(message) {
    const owner = modules.get(message.stamp?.module);
    if (!owner || typeof message.stamp.generation !== 'string' || message.stamp.generation.length > 64 || !Number.isInteger(message.stamp.catalogue) || message.stamp.catalogue < 1) throw new Error('generation');
    if (!owner.description || owner.generation !== message.stamp.generation || owner.catalogue !== message.stamp.catalogue) { if (owner.waiting.length >= 8) throw new Error('catalogue bound'); owner.waiting.push(message); return; }
    if (!owner.points.has(message.point) || !Number.isSafeInteger(message.rank)) throw new Error('point');
    values.set(message.point, message); notify();
  }
  function accept(topic, bytes) {
    if (closed || bytes.length > 4096) return fail();
    try {
      const message = JSON.parse(new TextDecoder().decode(bytes));
      if (message.v !== 1) throw new Error('version');
      if (topic === 'moli/v1/session') {
        if (session || typeof message.session !== 'string' || message.req !== `moli/v1/req/${message.session}`) throw new Error('session');
        session = message.session; epoch = message.epoch; requestTopic = message.req;
        const topics = [...modules.keys()].flatMap(id => [`moli/v1/meta/${id}`, `moli/v1/val/${id}`, `moli/v1/evt/${id}`, `moli/v1/avail/${id}`]); topics.push(`moli/v1/res/${session}`, 'moli/v1/sys/$hub');
        client.subscribe(topics, { qos: 0 }, error => { if (error) return fail(); snapshot(); }); notify(); return;
      }
      const [,, kind, id] = topic.split('/');
      if (kind === 'meta') {
        const owner = modules.get(id);
        if (!owner || message.kind !== 'describe' || message.module !== id || !Number.isInteger(message.catalogue) || message.catalogue < 1 || message.total < 1 || message.total > 32 || typeof message.b64 !== 'string' || message.b64.length > 2732) throw new Error('catalogue');
        if (owner.generation !== message.generation || owner.catalogue !== message.catalogue) {
          if (message.index !== 0) throw new Error('prefix');
          for (const point of owner.points) values.delete(point);
          const waiting = owner.waiting.filter(sample => sample.stamp.generation === message.generation);
          Object.assign(owner, { generation: message.generation, catalogue: message.catalogue, parts: [], waiting, description: null, points: new Set() });
        }
        if (message.index !== owner.parts.length) {
          // A requested snapshot may repeat the same immutable description.
          if (owner.description && message.index === 0) owner.parts = []; else throw new Error('description order');
        }
        const part = Uint8Array.from(atob(message.b64), c => c.charCodeAt(0));
        if (part.length > 2048) throw new Error('chunk bound');
        owner.parts.push(part);
        if (owner.parts.length === message.total) {
          const size = owner.parts.reduce((sum, part) => sum + part.length, 0); if (size > 65536) throw new Error('cold bound');
          const packed = new Uint8Array(size); let offset = 0; for (const part of owner.parts) { packed.set(part, offset); offset += part.length; }
          const description = JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(packed));
          if (description.devices.length > 1024 || description.devices.some(device => device.instance !== id)) throw new Error('scope');
          owner.points = new Set(description.devices.flatMap(device => device.points.map(point => `${device.id}/${point.key}`)));
          if (owner.points.size > 16384) throw new Error('point bound'); owner.description = description;
          const pending = owner.waiting.splice(0); for (const message of pending) value(message); notify();
        }
      } else if (kind === 'val') value(message);
      else if (kind === 'evt') {
        const owner = modules.get(id);
        if (!owner?.description || message.stamp?.generation !== owner.generation || message.stamp?.catalogue !== owner.catalogue || !owner.points.has(message.point)) throw new Error('occurrence');
        onEvent(message);
      } else if (kind === 'sys' && id === '$hub') { /* System continuity is implemented by the snapshot client. */ }
      else if (kind === 'avail' && modules.has(id)) { modules.get(id).availability = message; notify(); }
      else if (kind === 'res' && id === session) {
        if (message.epoch !== epoch) throw new Error('observer epoch');
        if (results.size >= 128 && !results.has(message.request_id)) throw new Error('result bound');
        if (!['confirme', 'execute', 'accepte', 'envoye', 'incertain', 'non_envoye', 'echec', 'refuse', 'retenue', 'snapshot'].includes(message.status)) {
          message.status = 'incertain'; message.sent = null; message.state_confirmed = false;
        }
        results.set(message.request_id, message); notify();
      } else throw new Error('scope');
    } catch { fail(); }
  }
  function snapshot() {
    if (!client || !session || closed) throw new Error('offline');
    client.publish(requestTopic, JSON.stringify({ v: 1, kind: 'snapshot', epoch, id: `snapshot_${++counter}` }), { qos: 0, retain: false });
  }
  return {
    async start(status, url) {
      if (closed || client || !status.enabled || status.modules.length > 32) throw new Error('disabled');
      for (const id of status.modules) modules.set(id, { id, generation: null, parts: [], waiting: [], points: new Set(), description: null });
      const connect = factory ?? (await import('mqtt')).connect;
      if (closed) throw new Error('offline');
      client = connect(url, { protocolVersion: 4, clean: true, reconnectPeriod: 0, resubscribe: false, queueQoSZero: false, connectTimeout: 2000, keepalive: 5 });
      client.on('message', accept); client.on('close', fail); client.on('error', fail); return client;
    },
    request(point, input) {
      if (!client || !session || closed || counter >= 128) throw new Error('offline');
      const owner = [...modules.values()].find(module => module.points.has(point));
      if (!owner?.description) throw new Error('catalogue');
      const id = `request_${++counter}`;
      client.publish(requestTopic, JSON.stringify({ v: 1, kind: 'request', epoch, id, point, value: input, generation: owner.generation, catalogue: owner.catalogue }), { qos: 0, retain: false }); return id;
    },
    snapshot, accept,
    close() { closed = true; session = undefined; client?.end(true); notify(); },
  };
}
