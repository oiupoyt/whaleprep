import test from 'node:test'; import assert from 'node:assert/strict'; import { createStore } from '../../static/js/exam-store.js';
const mem = () => { const m = new Map(); return { getItem: k => m.get(k) ?? null, setItem: (k, v) => m.set(k, v), removeItem: k => m.delete(k), size: () => m.size }; };
const mk = (send, storage = mem()) => createStore({ attempt: 'a', answers: { 1: { value: '', marked: false, ms: 0, seq: 0 } }, send, storage, now: () => 1000 });
const ok = async items => ({ status: 200, body: { saved: items.map(i => ({ qid: i.qid, seq: i.seq })) } });
test('a change during a save is sent afterwards', async () => {
  const sent = []; let open; const gate = new Promise(r => { open = r; });
  const s = mk(async items => { sent.push(items[0].value); if (sent.length === 1) await gate; return ok(items); });
  s.set(1, { value: 'A' }); const f = s.flush(); s.set(1, { value: 'C' }); open(); await f; await s.flush();
  assert.equal(sent.at(-1), 'C'); assert.equal(s.status(), 'saved');
});
for (const [code, want] of [[429, 'device'], [500, 'device'], [401, 'signed-out'], [409, 'closed']])
  test(`${code} never says saved`, async () => { const s = mk(async () => ({ status: code, body: {} })); s.set(1, { value: 'A' }); await s.flush(); assert.equal(s.status(), want); });
test('unsent answers survive a reload', async () => {
  const st = mem(); const a = mk(async () => { throw new Error('offline'); }, st); a.set(1, { value: 'B' }); await a.flush();
  const got = []; const b = mk(async i => { got.push(i[0].value); return ok(i); }, st); await b.flush(); assert.deepEqual(got, ['B']);
});

// ---- Beyond the plan ----
const blank = () => ({ value: '', marked: false, ms: 0, seq: 0 });
const three = () => ({ 1: blank(), 2: blank(), 3: blank() });
const make = (send, more = {}) => createStore({ attempt: 'a', answers: three(), send, storage: mem(), now: () => 1000, ...more });
const offline = async () => { throw new Error('offline'); };
// A server that keeps the highest seq, as the real one does.
const server = (start = three()) => {
  const rows = structuredClone(start), calls = [];
  return { rows, calls, load: async () => structuredClone(rows), send: async (items, o = {}) => {
    calls.push({ items: structuredClone(items), ...o });
    for (const i of items) if (i.seq > rows[i.qid].seq) rows[i.qid] = { value: i.value, marked: i.marked, ms: i.ms, seq: i.seq };
    return o.final ? { status: 200, body: { result_url: '/result/a' } } : { status: 200, body: { saved: items.map(i => ({ qid: i.qid, seq: rows[i.qid].seq })), ...(items.length ? {} : { answers: Object.entries(rows).filter(([, r]) => r.seq > 0).map(([qid, r]) => ({ qid: Number(qid), ...r })) }) } };
  } };
};

test('order holds when the clock stands still or goes back', async () => {
  let t = 1000; const seqs = []; const s = make(async i => { seqs.push(i[0].seq); return ok(i); }, { now: () => t });
  for (const [v, at] of [['A', 1000], ['B', 1000], ['C', 400]]) { t = at; s.set(1, { value: v }); await s.flush(); }
  assert.deepEqual(seqs, [1000, 1001, 1002]);
});
test('only one request is open at a time', async () => {
  let open = 0, most = 0;
  const s = make(async i => { most = Math.max(most, ++open); await new Promise(r => setTimeout(r, 5)); open--; return ok(i); });
  s.set(1, { value: 'A' }); const a = s.flush(); s.set(2, { value: 'B' }); await Promise.all([a, s.flush(), s.check(), s.finish()]); assert.equal(most, 1);
});
test('retries wait 1, 2, 4, 8, then 15 seconds, and start over after a success', async () => {
  const waits = []; let next, up = false;
  const s = make(i => (up ? ok(i) : offline()), { timer: { set: (f, ms) => { waits.push(ms); next = f; return 1; }, clear: () => {} } });
  s.set(1, { value: 'A' }); waits.length = 0;
  for (let i = 0; i < 6; i++) { await s.flush(); }
  assert.deepEqual(waits, [1000, 2000, 4000, 8000, 15000, 15000]);
  up = true; await next(); assert.equal(s.status(), 'saved');
  up = false; s.set(1, { value: 'B' }); waits.length = 0; await s.flush(); assert.deepEqual(waits, [1000]);
});
test('a retry in progress still says it is on the device', async () => {
  let open; const s = make(offline); s.set(1, { value: 'A' }); assert.equal(s.status(), 'saving'); await s.flush();
  const seen = []; s.subscribe(() => seen.push(s.status())); await s.flush(); assert.ok(seen.every(x => x === 'device'), seen.join());
});
test('a success without our answer in it is not a save', async () => {
  const s = make(async () => ({ status: 200, body: {} })); s.set(1, { value: 'A' }); await s.flush(); assert.equal(s.status(), 'device');
});
test('a newer answer from another device is shown, not hidden behind "saved"', async () => {
  const srv = server(); srv.rows[1] = { value: 'C', marked: false, ms: 0, seq: 5000 };
  const s = make(srv.send, { load: srv.load }), changed = []; s.subscribe(e => changed.push(...(e.changed || [])));
  s.set(1, { value: 'A' }); await s.flush();
  assert.equal(s.get(1).value, 'C'); assert.ok(changed.includes('1')); assert.equal(s.status(), 'saved');
  s.set(1, { value: 'B' }); await s.flush(); assert.equal(srv.rows[1].value, 'B');
});
test('if the newer answer cannot be read, it does not say saved', async () => {
  const srv = server(); srv.rows[1].seq = 5000; const s = make(srv.send, { load: offline }); s.set(1, { value: 'A' }); await s.flush(); assert.equal(s.status(), 'device');
});
test('two tabs offline do not wipe each other', async () => {
  const st = mem(), a = make(offline, { storage: st }), b = make(offline, { storage: st });
  a.set(1, { value: 'A' }); b.set(2, { value: 'B' }); await a.flush(); await b.flush();
  const srv = server(), c = make(srv.send, { storage: st }); await c.flush(); assert.deepEqual([srv.rows[1].value, srv.rows[2].value], ['A', 'B']);
});
test('a tab takes a newer answer from another tab and checks it with the server', async () => {
  const st = mem(), srv = server(), a = make(srv.send, { storage: st }), b = make(srv.send, { storage: st, now: () => 2000 });
  b.set(1, { value: 'C' }); const key = 'wp-exam:a:1'; a.sync(key, st.getItem(key));
  assert.equal(a.get(1).value, 'C'); assert.equal(a.status(), 'saving'); await a.flush(); assert.equal(a.status(), 'saved'); assert.equal(srv.rows[1].value, 'C');
  a.sync(key, JSON.stringify({ value: 'A', marked: false, ms: 0, seq: 3 })); assert.equal(a.get(1).value, 'C');
  a.sync('other', 'x'); a.sync(key, null); a.sync(key, '{broken'); assert.equal(a.get(1).value, 'C');
});
test('time alone never overwrites an answer', async () => {
  const srv = server(), s = make(srv.send); s.set(1, { ms: 5000 }); await s.flush(); assert.equal(srv.calls.length, 0); assert.equal(s.status(), 'saved');
  s.set(1, { value: 'A' }); await s.flush(); assert.equal(srv.rows[1].ms, 5000);
});
test('one refused answer does not hold back the rest', async () => {
  const srv = server(), s = make(async (i, o) => (i.some(x => x.qid === 2 && x.value === '9') ? { status: 422, body: { error: 'You have answered 5. Clear one first.' } } : srv.send(i, o)));
  const refused = []; s.subscribe(e => e.refused && refused.push(e.refused));
  s.set(1, { value: 'A' }); s.set(2, { value: '9' }); s.set(3, { value: 'B' }); await s.flush();
  assert.deepEqual([srv.rows[1].value, srv.rows[3].value, s.get(2).value], ['A', 'B', '']);
  assert.deepEqual(refused, [{ qid: '2', error: 'You have answered 5. Clear one first.' }]); assert.equal(s.status(), 'saved');
});
test('finishing sends every answer, then gives the result address and clears the device', async () => {
  const st = mem(), srv = server(), s = make(srv.send, { storage: st }); s.set(1, { value: 'A' }); await s.flush(); s.set(2, { value: 'B' });
  assert.deepEqual(await s.finish(), { ok: true, url: '/result/a', late: 0 });
  assert.deepEqual(srv.calls.at(-1).items.map(i => i.qid), [1, 2]); assert.equal(srv.calls.at(-1).final, true);
  assert.equal(s.status(), 'closed'); assert.equal(st.size(), 0);
  s.set(1, { value: 'D' }); assert.equal(s.get(1).value, 'A');
});
test('finishing offline keeps everything and can be tried again', async () => {
  const srv = server(); let up = false; const s = make((i, o) => (up ? srv.send(i, o) : offline())); s.set(1, { value: 'A' });
  assert.deepEqual(await s.finish(), { ok: false, status: 'device', error: '' });
  up = true; assert.equal((await s.finish()).ok, true); assert.equal(srv.rows[1].value, 'A');
});
test('a paper closed elsewhere still leads to its result and counts what came too late', async () => {
  const s = make(async () => ({ status: 409, body: { code: 'closed', result_url: '/result/a' } })); s.set(1, { value: 'A' });
  assert.deepEqual(await s.finish(), { ok: true, url: '/result/a', late: 1 });
});
test('checking with nothing to send finds a closed paper or an ended session', async () => {
  const a = make(async i => { assert.deepEqual(i, []); return { status: 409, body: { code: 'closed', result_url: '/result/a' } }; }); await a.check(); assert.equal(a.status(), 'closed'); assert.equal(a.result().url, '/result/a');
  const b = make(async () => ({ status: 401, body: {} })); await b.check(); assert.equal(b.status(), 'signed-out');
  const c = make(offline); await c.check(); assert.equal(c.status(), 'saved');
});
test('signing in again sends what was kept', async () => {
  const srv = server(); let out = true; const s = make((i, o) => (out ? { status: 401, body: {} } : srv.send(i, o))); s.set(1, { value: 'D' }); await s.flush(); out = false; await s.check();
  assert.equal(s.status(), 'saved'); assert.equal(srv.rows[1].value, 'D');
});
test('an older copy on the device gives way to the server', async () => {
  const st = mem(); st.setItem('wp-exam:a:1', JSON.stringify({ value: 'A', marked: false, ms: 0, seq: 5 }));
  const s = make(offline, { storage: st, answers: { ...three(), 1: { value: 'C', marked: false, ms: 0, seq: 9 } } }); assert.equal(s.get(1).value, 'C'); assert.equal(s.status(), 'saved'); assert.equal(st.size(), 0);
});
test('it admits when the device cannot keep answers', async () => {
  const bad = { getItem: () => { throw new Error('no'); }, setItem: () => { throw new Error('full'); }, removeItem: () => { throw new Error('no'); } };
  const s = make(offline, { storage: bad }); assert.equal(s.kept(), true); s.set(1, { value: 'A' }); await s.flush(); assert.equal(s.kept(), false); assert.equal(s.status(), 'device');
});
test('an answer given after a check found the session ended is still sent', async () => {
  const waits = [], s = make(async () => ({ status: 401, body: {} }), { timer: { set: (f, ms) => { waits.push(ms); return 1; }, clear: () => {} } });
  await s.check(); assert.equal(s.status(), 'signed-out'); s.set(1, { value: 'A' }); assert.equal(waits.length, 1);
});
test('a fault on the page does not stop saving', async () => {
  const srv = server(), s = make(srv.send), log = console.error; console.error = () => {};
  s.subscribe(() => { throw new Error('page fault'); }); s.set(1, { value: 'A' }); await s.flush(); console.error = log;
  assert.equal(srv.rows[1].value, 'A'); assert.equal(s.status(), 'saved');
});

// ---- Two devices ----
const newer = (value, more = {}) => ({ value, marked: false, ms: 0, seq: 5000, ...more });
test('checking takes newer answers given on another device', async () => {
  const srv = server(), s = make(srv.send), changed = []; s.set(1, { value: 'A' }); await s.flush(); srv.rows[1] = newer('C');
  s.subscribe(e => changed.push(...(e.changed || []))); await s.check();
  assert.equal(s.get(1).value, 'C'); assert.deepEqual(changed, ['1']); assert.equal(s.status(), 'saved');
});
test('checking sends first, then looks for newer answers', async () => {
  const srv = server(), s = make(srv.send); srv.rows[2] = newer('D'); s.set(1, { value: 'A' }); await s.check();
  assert.deepEqual([srv.rows[1].value, s.get(2).value], ['A', 'D']);
});
test('a server that sends no answers with the check is asked for the page', async () => {
  const srv = server(); srv.rows[1] = newer('C'); const s = make(async i => ({ status: 200, body: { saved: i.map(x => ({ qid: x.qid, seq: x.seq })) } }), { load: srv.load }); await s.check(); assert.equal(s.get(1).value, 'C');
});
test('marking on an out-of-date screen keeps the newer answer', async () => {
  const srv = server(), s = make(srv.send); s.set(1, { value: 'A' }); await s.flush(); srv.rows[1] = newer('C', { ms: 900 });
  s.set(1, { marked: true }); await s.flush();
  assert.deepEqual([srv.rows[1].value, srv.rows[1].marked, s.get(1).value, s.get(1).marked, s.status()], ['C', true, 'C', true, 'saved']);
  s.set(1, { marked: false }); await s.flush(); assert.deepEqual([srv.rows[1].value, srv.rows[1].marked], ['C', false]);
});
test('a mark made offline does not bring an old answer back after a reload', async () => {
  const st = mem(), old = { ...three(), 1: newer('A', { seq: 10 }) }, a = make(offline, { storage: st, answers: old }); a.set(1, { marked: true }); await a.flush();
  const srv = server(old); srv.rows[1] = newer('C'); const b = make(srv.send, { storage: st, answers: old }); await b.flush();
  assert.deepEqual([srv.rows[1].value, srv.rows[1].marked, b.get(1).value], ['C', true, 'C']);
});
test('a new answer on an out-of-date screen is the later one and wins', async () => {
  const srv = server(), s = make(srv.send, { now: () => 9000 }); srv.rows[1] = newer('C'); s.set(1, { value: 'B' }); s.set(1, { marked: true }); await s.flush(); assert.deepEqual([srv.rows[1].value, srv.rows[1].marked], ['B', true]);
});
test('only the plain answer fields are sent', async () => {
  const srv = server(), s = make(srv.send); s.set(1, { marked: true }); await s.flush(); await s.finish();
  for (const c of srv.calls) for (const i of c.items) assert.deepEqual(Object.keys(i).sort(), ['marked', 'ms', 'qid', 'seq', 'value']);
});

// ---- Odd replies ----
test('answers the server already has are not called late when only the reply was lost', async () => {
  let lost = true, closed = false; const srv = server();
  const s = make(async (i, o = {}) => {
    if (!o.final) { if (closed) return { status: 409, body: { code: 'closed', result_url: '/result/a' } }; throw new Error('offline'); }
    await srv.send(i, o); closed = true; if (lost) { lost = false; throw new Error('reply lost'); } return { status: 200, body: { result_url: '/result/a' } };
  });
  s.set(1, { value: 'A' }); assert.equal((await s.finish()).ok, false); assert.deepEqual(await s.finish(), { ok: true, url: '/result/a', late: 0 });
});
test('another account is told apart from a lost connection', async () => {
  const s = make(async () => ({ status: 404, body: {} })); s.set(1, { value: 'A' }); await s.flush(); assert.equal(s.status(), 'signed-out'); assert.equal(s.wrongAccount(), true);
});
test('a 200 that is not ours does not end the paper', async () => {
  const s = make(async () => ({ status: 200, body: null })); s.set(1, { value: 'A' }); assert.equal((await s.finish()).ok, false); assert.equal(s.status(), 'device');
});
test('one odd reply does not stop later saves', async () => {
  let odd = true; const srv = server(), s = make((i, o) => (odd ? { status: 200, body: { saved: 7 } } : srv.send(i, o))); s.set(1, { value: 'A' }); await s.flush(); assert.equal(s.status(), 'device'); odd = false; await s.flush(); assert.equal(s.status(), 'saved');
});
