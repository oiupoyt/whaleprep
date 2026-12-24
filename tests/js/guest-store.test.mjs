import test from 'node:test'; import assert from 'node:assert/strict';
import { KEY, NOTICE, istDay, inDays, daysAgo, stage, islands, current, nextStop, mistakes, due, week, record, choose, dueIds, empty, begin, answer, pending, mark, createStore } from '../../static/js/guest-store.js';

const DAY = 86_400_000;
const ist = text => Date.parse(`${text}:00+05:30`);
const units = [
  { id: 1, name: 'Unit 1', subject: 'Physics' },
  { id: 2, name: 'Unit 2', subject: 'Physics' },
  { id: 3, name: 'Unit 3', subject: 'Chemistry' },
  { id: 4, name: 'Chemical Thermodynamics', subject: 'Chemistry' },
  { id: 5, name: 'Unit 5', subject: 'Maths' },
  { id: 6, name: 'Binomial Theorem and Its Simple Applications', subject: 'Maths' },
];
const five = [units[0], units[1], units[2], units[3], units[4]];
const ten = right => Array.from({ length: 10 }, (_, i) => i < right);
const t = (unit, right, at, session = 's', qid = 1) => [qid, unit, right, right ? 4 : -1, at, session];
const reply = (right, marks = right ? 4 : -1, unit = 1, answer = 'A') => ({ right, answer, solution_html: `<p>FIXTURE-SOLUTION ${unit}</p>`, marks, unit_id: unit });
const mem = () => { const m = new Map(); return { getItem: k => m.has(k) ? m.get(k) : null, setItem: (k, v) => m.set(k, v), removeItem: k => m.delete(k), has: k => m.has(k), size: () => m.size }; };

// Time

test('IST days change at half past six UTC', () => {
  const half = (18 * 60 + 30) * 60_000;
  assert.deepEqual([istDay(0), istDay(half - 1), istDay(half), istDay(-half)], [0, 0, 1, -1]);
});

test('days read the way the member pages read them', () => {
  assert.deepEqual([-1, 0, 1, 3].map(inDays), ['today', 'today', 'tomorrow', 'in 3 days']);
  assert.deepEqual([-1, 0, 1, 3].map(daysAgo), ['today', 'today', 'yesterday', '3 days ago']);
});

// Stage and map

test('stages follow the same twenty-try cases as progress.rs', () => {
  const r = (right, n) => Array.from({ length: n }, (_, i) => i < right);
  assert.deepEqual([stage([]), stage(r(3, 10)), stage(r(4, 10)), stage(r(11, 20)), stage(r(7, 10)), stage(r(7, 9))], [0, 1, 2, 3, 4, 3]);
  assert.deepEqual([stage(r(0, 1)), stage(r(1, 1)), stage(r(13, 20)), stage(r(20, 20)), stage(r(10, 19))], [1, 3, 3, 4, 2]);
});

test('islands follow the latest twenty tries', () => {
  const now = ist('2026-12-23T12:00');
  const tries = [...Array.from({ length: 30 }, () => t(1, false, now - 5 * DAY, 'a')), ...Array.from({ length: 14 }, () => t(1, true, now - DAY, 'b'))];
  assert.deepEqual(islands(units, tries)[0], { unit_id: 1, name: 'Unit 1', subject: 'Physics', stage: 4, accuracy: 70, tries: 44 });
  assert.deepEqual(islands(units, tries)[1], { unit_id: 2, name: 'Unit 2', subject: 'Physics', stage: 0, accuracy: null, tries: 0 });
  assert.equal(current(units, tries), 1);
});

test('accuracy never claims more than the stage', () => {
  const now = ist('2026-12-23T12:00');
  const tries = [...Array.from({ length: 16 }, () => t(1, true, now - DAY)), ...Array.from({ length: 7 }, () => t(1, false, now))];
  const one = islands(units, tries)[0];
  assert.deepEqual([one.stage, one.accuracy], [3, 65]);
  const two = islands(units, [t(2, true, now), t(2, true, now), t(2, false, now)])[1];
  assert.equal(two.accuracy, 66);
  assert.equal(current(units, [...tries, t(4, true, now + 60_000)]), 4);
});

// Next stop

test('a new guest starts at the first chapter of the list', () => {
  assert.deepEqual(nextStop(units, [], ist('2026-12-23T12:00')), { unit_id: 1, unit: 'Unit 1', reason: 'You have not tried this chapter yet.' });
});

test('next is where the latest twenty lost most marks', () => {
  const now = ist('2026-12-23T12:00');
  const tries = [t(3, true, now - 90 * DAY), t(3, false, now - 90 * DAY), t(3, false, now - 90 * DAY)];
  assert.deepEqual(nextStop(units, tries, now), { unit_id: 3, unit: 'Unit 3', reason: 'You lost 10 marks in your last 3 questions here.' });
  const many = [...tries, ...Array.from({ length: 25 }, () => t(5, false, now - 50 * DAY))];
  assert.equal(nextStop(units, many, now).reason, 'You lost 100 marks in your last 20 questions here.');
  const newer = [...many, ...ten(9).map(right => t(5, right, now - DAY)), ...ten(10).map(right => t(5, right, now - DAY))];
  assert.equal(nextStop(units, newer, now).unit_id, 3);
  const changed = [...newer, t(2, false, now), ...Array.from({ length: 18 }, () => t(3, true, now))];
  assert.deepEqual(nextStop(units, changed, now), { unit_id: 2, unit: 'Unit 2', reason: 'You lost 5 marks on your last question here.' });
});

test('a lit chapter is not suggested for its losses', () => {
  const now = ist('2026-12-23T12:00');
  const tries = [...ten(7).map(right => t(1, right, now)), ...ten(7).map(right => t(1, right, now))];
  assert.equal(islands(units, tries)[0].stage, 4);
  assert.deepEqual(nextStop(units, tries, now), { unit_id: 2, unit: 'Unit 2', reason: 'You have not tried this chapter yet.' });
  assert.equal(nextStop(units, [...tries, t(3, false, now), t(3, true, now)], now).unit_id, 3);
});

test('the same chapter is skipped when it was the last two sessions', () => {
  const now = ist('2026-12-23T12:00');
  const tries = [t(4, false, now - 3 * DAY, 'a'), t(4, false, now - 2 * DAY, 'b')];
  assert.equal(nextStop(units, tries, now).unit_id, 1);
  assert.equal(nextStop(units, [...tries, t(1, true, now, 'c')], now).unit_id, 4, 'something else came between');
});

test('retry and unanswered sessions do not break the run', () => {
  const now = ist('2026-12-23T12:00');
  const tries = [t(4, false, now - 2 * DAY, 'a'), t(2, true, now - DAY, null), t(4, false, now - DAY, 'b')];
  assert.equal(nextStop(units, tries, now).unit_id, 1);
  assert.equal(nextStop(units, tries.slice(0, 2), now).unit_id, 4);
});

test('the only chapter left is still suggested', () => {
  const now = ist('2026-12-23T12:00');
  const one = [units[3]];
  const tries = [t(4, false, now - 2 * DAY, 'a'), t(4, false, now - DAY, 'b'), t(4, false, now, 'c')];
  assert.equal(nextStop(one, tries, now).unit_id, 4);
});

test('when everything is lit the one left longest is next', () => {
  const now = ist('2026-12-23T12:00');
  const days = [[1, 3], [2, 9], [3, 1], [4, 12], [5, 2], [6, 4]];
  const tries = days.flatMap(([unit, ago]) => ten(8).map(right => t(unit, right, now - ago * DAY)));
  assert.deepEqual(nextStop(units, tries, now), { unit_id: 4, unit: 'Chemical Thermodynamics', reason: 'You last practised this 12 days ago.' });
  const fresh = [...tries.filter(row => row[1] !== 3 || row[4] === now), t(3, true, now)];
  assert.deepEqual(nextStop(units, fresh, now), { unit_id: 3, unit: 'Unit 3', reason: 'You last practised this today.' });
});

// Mistakes

const after = answers => {
  let rows = {};
  for (const [day, right] of answers) rows = record(rows, 1, right, day);
  return rows['1'] ?? null;
};

test('a mistake is due the next day then three days later', () => {
  assert.deepEqual(after([[10, false]]), [0, 11, 10]);
  assert.deepEqual(after([[10, false], [11, true]]), [1, 14, 11]);
  assert.deepEqual(after([[10, false], [11, true], [14, true]]), null);
  assert.deepEqual(after([[10, false], [20, true]]), [1, 23, 20]);
});

test('right before it is due changes nothing', () => {
  assert.deepEqual(after([[10, false], [10, true]]), [0, 11, 10]);
  assert.deepEqual(after([[10, false], [11, true], [11, true]]), [1, 14, 11]);
  assert.deepEqual(after([[10, false], [11, true], [13, true]]), [1, 14, 11]);
});

test('wrong starts over', () => {
  assert.deepEqual(after([[10, false], [11, true], [12, false]]), [0, 13, 12]);
  assert.deepEqual(after([[10, false], [11, true], [11, false]]), [0, 12, 11]);
});

test('right first time is not a mistake', () => {
  assert.equal(after([[10, true]]), null);
});

test('mistakes wait their day and count what is already due', () => {
  const rows = { 1: [0, 11, 10], 2: [1, 14, 11], 3: [0, 11, 10] };
  assert.deepEqual(mistakes({}, 10 * DAY), []);
  const now = 10 * DAY;
  assert.deepEqual(mistakes(rows, now), [[1, 2], [4, 1]]);
  assert.equal(due(rows, now), 0);
  assert.equal(due(rows, now + DAY), 2);
  assert.equal(due(rows, now + 5 * DAY), 3);
  assert.deepEqual(mistakes({ 1: [0, -5, -6] }, now), [[0, 1]]);
});

// Week

test('a study day has ten tries and weeks start on Monday in IST', () => {
  const now = ist('2026-12-23T12:00');
  const tries = [];
  for (let i = 0; i < 10; i++) tries.push(t(1, true, ist('2026-12-20T23:59'), 's', i + 1));
  assert.deepEqual(week(tries, 5, now), { done: 0, goal: 5 }, 'Sunday was last week');
  for (let i = 0; i < 10; i++) tries.push(t(1, true, ist('2026-12-21T00:00'), 's', i + 1));
  assert.equal(week(tries, 5, now).done, 1);
  for (let i = 0; i < 9; i++) tries.push(t(1, true, ist('2026-12-22T12:00'), 's', i + 1));
  assert.equal(week(tries, 5, now).done, 1);
  tries.push(t(2, false, ist('2026-12-22T23:59')));
  for (let i = 0; i < 10; i++) tries.push(t(2, false, ist('2026-12-23T00:00'), 's', i + 1));
  assert.equal(week(tries, 5, now).done, 3);
  assert.equal(week(tries, 5, ist('2026-12-28T00:00')).done, 0);
});

// Picking questions

test('unseen questions come first, then those tried longest ago', () => {
  const tries = [t(1, true, 100, 'a', 1), t(1, true, 300, 'b', 2), t(1, true, 50, 'c', 3)];
  assert.deepEqual(choose([1, 2, 3, 4, 5], tries, 10), [4, 5, 3, 1, 2]);
  assert.deepEqual(choose([1, 2, 3, 4, 5], tries, 2), [4, 5]);
});

test('retry ids are the due ones, oldest due first and at most ten', () => {
  const rows = { 2: [0, 10, 9], 1: [0, 9, 8], 3: [0, 20, 19], 4: [0, 10, 8] };
  assert.deepEqual(dueIds(rows, 10 * DAY), [1, 2, 4]);
  assert.deepEqual(dueIds(rows, 10 * DAY, 2), [1, 2]);
});

// Device

const blank = () => empty();

test('the store has the one key and starts at version one with goal five', () => {
  assert.equal(KEY, 'whaleprep-guest');
  assert.deepEqual(blank(), { v: 1, tries: [], retries: {}, open: {}, goal: 5 });
  assert.equal(NOTICE, 'This browser is not keeping your progress.');
});

test('a session keeps its questions and answers across a reload', () => {
  const st = mem();
  const a = createStore(st);
  a.begin(1, [1, 2], 1000, 's');
  a.answer('s', 1, 'A');
  a.mark('s', 1, reply(true), 2000);
  assert.deepEqual(JSON.parse(st.getItem(KEY)).open.s, { id: 's', unit: 1, qids: [1, 2], answers: { 1: { value: 'A', right: true, answer: 'A', solution_html: '<p>FIXTURE-SOLUTION 1</p>', marks: 4, unit_id: 1 } } });
  const b = createStore(st);
  assert.deepEqual(b.state().open.s.qids, [1, 2]);
  assert.equal(b.state().open.s.answers[1].right, true);
  assert.deepEqual(b.state().tries, [[1, 1, true, 4, 2000, 's']]);
  assert.deepEqual(b.state().retries, {});
});

test('a failed answer can be sent again and is counted once', () => {
  const st = mem();
  const a = createStore(st), day10 = 10 * DAY;
  a.begin(1, [1], 1000, 's');
  a.answer('s', 1, 'B');
  assert.deepEqual(pending(a.state()), [{ session: 's', qid: 1, value: 'B' }]);
  const b = createStore(st);
  assert.deepEqual(pending(b.state()), [{ session: 's', qid: 1, value: 'B' }], 'pending survives a reload');
  b.mark('s', 1, reply(false), day10);
  b.mark('s', 1, reply(false), day10 + 1000);
  const c = createStore(st);
  assert.equal(c.state().tries.length, 1);
  assert.deepEqual(c.state().retries, { 1: [0, 11, 10] });
  assert.deepEqual(pending(c.state()), []);
});

test('a retry session goes into the device and updates the mistake list', () => {
  const st = mem();
  const a = createStore(st);
  a.begin(null, [7], 1000, 'r');
  a.answer('r', 7, 'A');
  a.mark('r', 7, reply(true, 4, 4), ist('2026-12-23T12:00'));
  assert.deepEqual(a.state().tries, [[7, 4, true, 4, ist('2026-12-23T12:00'), null]]);
  assert.deepEqual(a.state().retries, {});
});

test('only the latest five thousand tries are kept', () => {
  const st = mem();
  st.setItem(KEY, JSON.stringify({ v: 1, tries: Array.from({ length: 5000 }, (_, i) => [i + 1, 1, true, 4, i, 'old']), retries: {}, open: { s: { id: 's', unit: 1, qids: [7], answers: {} } }, goal: 5 }));
  const a = createStore(st);
  a.answer('s', 7, 'A');
  a.mark('s', 7, reply(true), 9000);
  const tries = JSON.parse(st.getItem(KEY)).tries;
  assert.equal(tries.length, 5000);
  assert.equal(tries[0][0], 2);
  assert.deepEqual(tries.at(-1), [7, 1, true, 4, 9000, 's']);
});

test('two tabs read the store again before each write', () => {
  const st = mem();
  const a = createStore(st), b = createStore(st);
  a.begin(1, [1, 2], 1000, 's');
  b.answer('s', 2, 'B');
  a.answer('s', 1, 'A');
  assert.deepEqual(Object.keys(JSON.parse(st.getItem(KEY)).open.s.answers).sort(), ['1', '2']);
  a.mark('s', 1, reply(true), 2000);
  b.mark('s', 2, reply(false), 2000);
  const tries = JSON.parse(st.getItem(KEY)).tries;
  assert.deepEqual(tries.map(row => row[0]), [1, 2]);
});

test('corrupt storage says so and practice still works', () => {
  const st = mem();
  st.setItem(KEY, '{broken');
  const a = createStore(st);
  assert.equal(a.kept(), false);
  assert.equal(a.notice(), NOTICE);
  a.begin(1, [1], 1000, 's');
  a.answer('s', 1, 'A');
  a.mark('s', 1, reply(true), 2000);
  assert.equal(a.state().tries.length, 1);
  assert.equal(a.state().open.s.answers[1].right, true);
  assert.equal(st.getItem(KEY), '{broken');
});

test('full storage says so and practice still works', () => {
  const st = mem();
  const set = st.setItem;
  st.setItem = () => { throw new Error('full'); };
  const a = createStore(st);
  a.begin(1, [1, 2], 1000, 's');
  a.answer('s', 1, 'A');
  a.mark('s', 1, reply(true), 2000);
  a.answer('s', 2, 'B');
  a.mark('s', 2, reply(false), 3000);
  assert.equal(a.kept(), false);
  assert.equal(a.notice(), NOTICE);
  assert.equal(a.state().tries.length, 2);
  assert.equal(st.getItem(KEY), null);
  st.setItem = set;
});

test('blocked storage says so and practice still works', () => {
  const bad = { getItem: () => { throw new Error('no'); }, setItem: () => { throw new Error('no'); }, removeItem: () => { throw new Error('no'); } };
  const a = createStore(bad);
  assert.equal(a.kept(), false);
  assert.equal(a.notice(), NOTICE);
  a.begin(1, [1], 1000, 's');
  a.answer('s', 1, 'A');
  a.mark('s', 1, reply(true), 2000);
  assert.equal(a.state().tries.length, 1);
});

test('delete my progress clears the device', () => {
  const st = mem();
  const a = createStore(st);
  a.begin(1, [1], 1000, 's');
  a.answer('s', 1, 'A');
  a.mark('s', 1, reply(true), 2000);
  a.clear();
  assert.equal(st.has(KEY), false);
  assert.deepEqual(a.state(), blank());
  assert.deepEqual(createStore(st).state(), blank());
});

test('mark keeps the latest five thousand tries', () => {
  const tries = Array.from({ length: 5000 }, (_, i) => t(1, true, i, `old${i}`, 1));
  const state = { ...begin(empty(), 1, [1], 5001, 's'), tries };
  const next = mark(answer(state, 's', 1, 'A'), 's', 1, reply(true), 9000);
  assert.equal(next.tries.length, 5000);
  assert.equal(next.tries[0][4], 1);
  assert.deepEqual(next.tries.at(-1), [1, 1, true, 4, 9000, 's']);
});
