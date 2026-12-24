import test from 'node:test'; import assert from 'node:assert/strict';
import * as guest from '../../static/js/guest-store.js';

const { KEY, NOTICE, createStore, empty, islands, resume, forget } = guest;
const units = [{ id: 1, name: 'Unit 1', subject: 'Physics' }, { id: 2, name: 'Unit 2', subject: 'Physics' }];
const reply = (right, unit = 1) => ({ right, answer: 'A', solution_html: `<p>FIXTURE-SOLUTION ${unit}</p>`, marks: right ? 4 : -1, unit_id: unit });
const mem = () => { const m = new Map(); return { getItem: k => m.has(k) ? m.get(k) : null, setItem: (k, v) => m.set(k, v), removeItem: k => m.delete(k), has: k => m.has(k), size: () => m.size }; };

test('two tabs keep their own open sessions and each answer goes to its own', () => {
  const st = mem(), a = createStore(st), b = createStore(st);
  a.begin(1, [1, 2], 1000, 's1');
  a.answer('s1', 1, 'A');
  b.begin(2, [3, 4], 2000, 's2');
  b.answer('s2', 3, 'B');
  assert.deepEqual(guest.pending(b.read()).map(p => [p.session, p.qid, p.value]), [['s1', 1, 'A'], ['s2', 3, 'B']]);
  a.mark('s1', 1, reply(true), 3000);
  a.mark('s1', 1, reply(true), 4000);
  b.mark('s2', 3, reply(true, 2), 3000);
  const saved = JSON.parse(st.getItem(KEY));
  assert.deepEqual(Object.keys(saved.open).sort(), ['s1', 's2']);
  assert.equal(saved.open.s1.answers['1'].right, true);
  assert.equal(saved.open.s2.answers['3'].right, true);
  assert.deepEqual(saved.tries.map(row => [row[0], row[1], row[5]]), [[1, 1, 's1'], [3, 2, 's2']]);
  for (let i = 0; i < 6; i++) a.begin(3, [9], 5000 + i, `x${i}`);
  assert.deepEqual(Object.keys(JSON.parse(st.getItem(KEY)).open), ['x1', 'x2', 'x3', 'x4', 'x5']);
});

test('the store resumes the latest unfinished session of a chapter', () => {
  let state = guest.begin(empty(), 1, [1], 1000, 'old');
  state = guest.answer(state, 'old', 1, 'A');
  state = guest.mark(state, 'old', 1, reply(true), 2000);
  state = guest.begin(state, 1, [2], 3000, 'new');
  state = guest.begin(state, 2, [3], 4000, 'other');
  assert.equal(resume(state, 1).id, 'new');
  state = guest.mark(guest.answer(state, 'new', 2, 'A'), 'new', 2, reply(true), 5000);
  assert.equal(resume(state, 1), null);
  assert.equal(resume(state, 2).id, 'other');
});

test('bad rows are dropped and the notice shows', () => {
  const st = mem();
  st.setItem(KEY, JSON.stringify({ v: 1, tries: [null, [1, 1, true, 4, 100, 's'], 'x', [2, 1, 'yes', 4, 100, 's']], retries: { 1: null, 2: [0, 11, 10], 3: [0, 'x', 10] }, open: { s: { id: 's', unit: 1, qids: [1, 2], answers: { 1: null } }, bad: null }, goal: 5 }));
  const a = createStore(st);
  assert.equal(a.kept(), false);
  assert.equal(a.notice(), NOTICE);
  assert.deepEqual(a.state().tries, [[1, 1, true, 4, 100, 's']]);
  assert.deepEqual(a.state().retries, { 2: [0, 11, 10] });
  assert.deepEqual(Object.keys(a.state().open), ['s']);
  assert.deepEqual(a.state().open.s.answers, {});
  assert.equal(islands(units, a.state().tries)[0].tries, 1);
  st.setItem(KEY, JSON.stringify({ v: 1, tries: { nope: true }, retries: {}, open: {}, goal: 5 }));
  assert.deepEqual(createStore(st).state(), empty());
});

test('full storage is noticed as soon as the store opens', () => {
  const st = mem();
  st.setItem = () => { throw new Error('full'); };
  const a = createStore(st);
  assert.equal(a.kept(), false);
  assert.equal(a.notice(), NOTICE);
});

test('a session cleared in another tab is not saved again', () => {
  const st = mem(), a = createStore(st), b = createStore(st);
  a.begin(1, [1, 2], 1000, 's');
  b.clear();
  a.answer('s', 2, 'B');
  a.mark('s', 2, reply(false), 2000);
  assert.equal(st.getItem(KEY), null);
  assert.deepEqual(a.state().tries, []);
  assert.equal(a.state().open.s, undefined);
});

test('forgotten retry ids leave the device', () => {
  let state = empty();
  state = { ...state, retries: { 1: [0, 11, 10], 2: [0, 12, 10] } };
  state = guest.begin(state, null, [1, 2], 1000, 'r');
  state = guest.answer(state, 'r', 1, 'A');
  const next = forget(state, 'r', [1]);
  assert.deepEqual(next.retries, { 2: [0, 12, 10] });
  assert.deepEqual(next.open.r.qids, [2]);
  assert.deepEqual(next.open.r.answers, {});
});
