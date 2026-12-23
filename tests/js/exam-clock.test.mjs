import test from 'node:test'; import assert from 'node:assert/strict'; import { createClock, show, notice } from '../../static/js/exam-clock.js';
const rig = () => { const t = { date: 5_000_000, tick: 0 }; const c = createClock({ now: 1_000_000, deadline: 1_600_000, date: () => t.date, tick: () => t.tick }); return { t, c, pass: ms => { t.date += ms; t.tick += ms; } }; };
test('time left follows the server, not the device', () => { const { c, pass } = rig(); assert.equal(c.left(), 600_000); pass(10_000); assert.equal(c.left(), 590_000); assert.equal(c.now(), 1_010_000); assert.equal(c.unsure(), false); });
test('sleep counts even if the page timer stood still', () => { const { c, t } = rig(); t.date += 700_000; assert.ok(c.left() < 0); assert.equal(c.unsure(), true); });
test('turning the device clock back gains nothing', () => { const { c, t } = rig(); t.date -= 3_600_000; t.tick += 60_000; assert.equal(c.left(), 540_000); });
test('the server corrects a jumped clock', () => { const { c, t } = rig(); t.date += 3_600_000; t.tick += 1000; assert.equal(c.unsure(), true); c.sync(1_001_000, 1_600_000); assert.equal(c.left(), 599_000); assert.equal(c.unsure(), false); });
test('nonsense from a reply is ignored', () => { const { c } = rig(); c.sync(undefined, undefined); assert.equal(c.left(), 600_000); });
test('the clock reads like the mockup', () => { assert.deepEqual([8_048_000, 59_000, 59_001, 0, -5].map(show), ['2:14:08', '0:00:59', '0:01:00', '0:00:00', '0:00:00']); });
test('time is spoken at 30, 10, 5 and 1 minutes only', () => {
  const m = 60_000; assert.equal(notice(30 * m + 500, 30 * m - 500), '30 minutes left'); assert.equal(notice(10 * m + 1, 10 * m), '10 minutes left'); assert.equal(notice(m + 1, m), '1 minute left');
  assert.equal(notice(29 * m, 28 * m), ''); assert.equal(notice(40 * m, 4 * m), '5 minutes left'); assert.equal(notice(5 * m, 5 * m - 1), ''); assert.equal(notice(40 * m, -1), '');
});
