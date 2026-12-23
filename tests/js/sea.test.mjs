import test from 'node:test'; import assert from 'node:assert/strict'; import { layoutSea, planSea, berth, describe, seaLayoutFor } from '../../static/js/sea.js';
import { UNITS } from './units.mjs';
const mk = n => Array.from({ length: n }, (_, i) => ({ unit_id: i + 1, name: 'Unit ' + i, stage: i % 5 }));
for (const [layout, w] of [['phone', 390], ['wide', 760]]) for (const n of [14, 20, 21]) test(`${layout} ${n} islands stay apart and inside`, () => {
  const p = layoutSea(mk(n), layout);
  for (const a of p) { assert.ok(a.x - a.r * 1.5 >= 0 && a.x + a.r * 1.5 <= w); }
  for (let i = 0; i < n; i++) for (let j = i + 1; j < n; j++) assert.ok(Math.abs(p[i].x - p[j].x) > p[i].r + p[j].r || Math.abs(p[i].y - p[j].y) > (p[i].r + p[j].r) * 0.52 + 44, `${i} hits ${j}`);
});
test('same input, same sea', () => assert.deepEqual(layoutSea(mk(20), 'wide'), layoutSea(mk(20), 'wide')));

const hit = (a, b) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
const inside = (b, plan) => b.x >= 0 && b.x + b.w <= plan.width && b.y >= 0 && b.y + b.h <= plan.height;
const stages = { none: () => 0, all: () => 4, mixed: i => i % 5, reversed: i => 4 - i % 5 };
for (const layout of ['phone', 'wide']) for (const [subject, names] of Object.entries(UNITS)) for (const [kind, stage] of Object.entries(stages)) {
  test(`${layout} ${subject}, ${kind} stages: labels and whale are clear of everything`, () => {
    const plan = planSea(names.map((name, i) => ({ unit_id: i + 1, name, stage: stage(i) })), layout), p = plan.stops;
    p.forEach((a, i) => {
      assert.ok(inside(a.body, plan) && inside(a.label, plan), `${names[i]} leaves the sea`);
      assert.ok(!hit(a.label, a.body), `${names[i]} label covers its own island`);
      assert.equal(a.label.lines.join(' '), names[i]);
      p.forEach((b, j) => { if (i !== j) { assert.ok(!hit(a.label, b.label) && !hit(a.label, b.body) && !hit(a.body, b.body), `${names[i]} hits ${names[j]}`); } });
      for (let to = 0; to < p.length; to++) {
        const w = berth(plan, i, to);
        assert.ok(inside(w, plan));
        p.forEach((b, j) => assert.ok(!hit(w, b.body) && !hit(w, b.label), `whale at ${names[i]} hits ${names[j]}`));
      }
    });
  });
}
test('an island growing does not move the others', () => {
  const a = mk(20), b = a.map(o => ({ ...o, stage: 4 }));
  assert.deepEqual(layoutSea(a, 'phone').map(p => [p.x, p.y]), layoutSea(b, 'phone').map(p => [p.x, p.y]));
});
test('the whale faces the island it is heading for', () => {
  const plan = planSea(mk(20), 'phone');
  for (let i = 0; i < 20; i++) for (let j = 0; j < 20; j++) { const w = berth(plan, i, j); assert.equal(w.flip, plan.stops[j].x > w.x + w.w / 2); }
});
test('empty sea does not throw', () => { assert.deepEqual(layoutSea([], 'phone'), []); assert.ok(planSea([], 'wide').height > 0); });
test('progress is described in words', () => {
  assert.equal(describe({ name: 'Optics', stage: 0, accuracy: null, tries: 0 }), 'Optics, not started');
  assert.equal(describe({ name: 'Optics', stage: 2, accuracy: 52, tries: 24 }), 'Optics, greenery, 52% right lately, 24 questions tried');
  assert.equal(describe({ name: 'Optics', stage: 4, accuracy: 80, tries: 1 }), 'Optics, lighthouse lit, 80% right lately, 1 question tried');
});
test('narrow panels use the phone sea', () => { assert.equal(seaLayoutFor(390), 'phone'); assert.equal(seaLayoutFor(504), 'phone'); assert.equal(seaLayoutFor(820), 'wide'); });
