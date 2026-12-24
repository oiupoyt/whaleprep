// The sea map. Layout is plain arithmetic with no page access, so it can be tested in Node.
// Colours live in tokens.css and map.css; shapes here only carry class names.

const NS = 'http://www.w3.org/2000/svg';
export const STAGES = ['Not started', 'Sandbar', 'Greenery', 'Hills', 'Lighthouse lit'];

// What a session did to a chapter's island. '' when there is nothing to say.
const NOW = ['', 'a sandbar', 'greenery', 'hills'], STILL = ['', 'is still a sandbar', 'still has its greenery', 'still has its hills', 'still has its lighthouse'];
export function growth(name, before, after) {
  if (after > before) return before ? `${name} has grown: ${STAGES[after].toLowerCase()}.` : `${name} is on the map.`;
  if (after < before) return `${name} is back to ${NOW[after]}.`;
  return after ? `${name} ${STILL[after]}.` : '';
}

// Sizes are in sea units; the phone sea is 390 units wide, the wide sea 760.
const SEAS = {
  phone: {
    width: 390, boat: 58, font: 16, line: 19, label: 168, gap: 20,
    x: [[80, 306], [86, 311], [79, 302], [84, 309]],
    drop: [[0, 16], [12, 0], [0, 10], [18, 0]],
    r: [36, 38, 40, 42, 44],
  },
  wide: {
    width: 760, boat: 70, font: 16, line: 19, label: 210, gap: 22,
    x: [[112, 378, 642], [122, 384, 650], [108, 374, 640]],
    drop: [[52, 0, 14], [0, 40, 8], [30, 0, 44]],
    r: [42, 45, 48, 51, 54],
  },
};
const BOAT = 72; // how tall and wide the drawing below is

export const seaLayoutFor = width => (width >= 640 ? 'wide' : 'phone');

// Label widths are estimated, because Node has no fonts. Each class rounds up from Source Sans 3 semibold.
function textWidth(text, size) {
  let em = 0;
  for (const c of text) em += /[ijl.,'|!:; -]/.test(c) ? 0.3 : /[ftr()]/.test(c) ? 0.38 : /[mwMW]/.test(c) ? 0.87 : /[A-Z0-9]/.test(c) ? 0.63 : 0.56;
  return em * size;
}

function wrap(text, size, max) {
  const fill = limit => {
    const lines = [];
    for (const word of text.split(' ')) {
      const longer = lines.length ? `${lines.at(-1)} ${word}` : word;
      if (lines.length && textWidth(longer, size) <= limit) lines[lines.length - 1] = longer; else lines.push(word);
    }
    return lines;
  };
  let lines = fill(max);
  // Narrow the block while the line count holds, so no line is left with a single short word.
  for (let w = max - 4; w > 40; w -= 4) { const next = fill(w); if (next.length > lines.length) break; lines = next; }
  return lines;
}

export function planSea(islands, layout) {
  const sea = SEAS[layout], cols = sea.x[0].length, biggest = sea.r.at(-1), stops = [], rows = [];
  let top = 16;
  for (let at = 0, n = 0; at < islands.length; at += cols, n++) {
    const xs = sea.x[n % sea.x.length], drop = sea.drop[n % sea.drop.length];
    const row = { top, floor: Infinity, xs };
    let bottom = top;
    islands.slice(at, at + cols).forEach((o, i) => {
      const col = n % 2 ? cols - 1 - i : i, stage = o.stage || 0, r = sea.r[stage];
      const x = xs[col], y = top + Math.ceil(biggest * 1.2) + drop[col];
      const lines = wrap(o.name, sea.font, sea.label - 16);
      const w = Math.ceil(Math.max(...lines.map(l => textWidth(l, sea.font)))) + 16, h = lines.length * sea.line + 5;
      const label = { x: Math.min(Math.max(x - w / 2, 6), sea.width - w - 6), y: y + Math.round(biggest * 0.69) + 11, w, h, lines };
      // Lighthouse roof or palm tops above, beach edge below.
      const body = { x: x - r * 1.28, y: y - r * 1.2, w: r * 2.56, h: r * 1.2 + r * 0.66 + 8 };
      stops.push({ x, y, r, stage, row: n, col, label, body });
      row.floor = Math.min(row.floor, label.y);
      bottom = Math.max(bottom, label.y + h);
    });
    rows.push(row);
    top = bottom + sea.gap;
  }
  return { layout, width: sea.width, height: Math.max(top + 6, 200), boat: sea.boat, stops, rows };
}

export const layoutSea = (islands, layout) => planSea(islands, layout).stops.map(({ x, y, r }) => ({ x, y, r }));

// Every row keeps clear water between its columns. The boat waits there, on the side it is heading to.
export function berth(plan, at, to = at) {
  const s = plan.stops[at], row = plan.rows[s.row], last = row.xs.length - 1, goal = plan.stops[to];
  const right = s.col === 0 || (s.col < last && (goal.row === s.row ? goal.col >= s.col : (s.row % 2 === 0) === (to > at)));
  const x = (s.x + row.xs[s.col + (right ? 1 : -1)]) / 2, w = plan.boat, h = w;
  const y = Math.min(Math.max(s.y - h * 0.6, row.top), row.floor - h - 6);
  return { x: x - w / 2, y, w, h, flip: goal.x > x }; // it is drawn sailing left
}

export function describe(o) {
  if (!o.stage && !o.tries) return `${o.name}, not started`;
  const bits = [o.name, STAGES[o.stage || 0].toLowerCase()];
  if (o.accuracy != null) bits.push(`${o.accuracy}% right lately`);
  if (o.tries) bits.push(`${o.tries} question${o.tries === 1 ? '' : 's'} tried`);
  return bits.join(', ');
}

// ---- Drawing ----

function el(parent, tag, attrs, text) {
  const e = document.createElementNS(NS, tag);
  for (const k in attrs) e.setAttribute(k, attrs[k]);
  if (text != null) e.textContent = text;
  parent.append(e);
  return e;
}

function html(parent, tag, props, text) {
  const e = Object.assign(document.createElement(tag), props);
  if (text != null) e.textContent = text;
  parent.append(e);
  return e;
}

function coast(rx, ry, k, scale, dy) {
  let d = '';
  for (let i = 0; i < 64; i++) {
    const a = i / 64 * Math.PI * 2, r = 1 + 0.09 * Math.sin(2 * a + k) + 0.06 * Math.sin(3 * a + k * 2.3) + 0.025 * Math.sin(5 * a + k * 1.7);
    d += `${i ? 'L' : 'M'}${(Math.cos(a) * rx * r * scale).toFixed(1)} ${(Math.sin(a) * ry * r * scale + dy).toFixed(1)}`;
  }
  return d + 'Z';
}

const LEAVES = [
  ['M7 -22 Q-4 -31 -11 -19 Q-3 -24 7 -20Z', 'leaf'], ['M7 -22 Q18 -33 25 -20 Q16 -25 7 -20Z', 'leaf'],
  ['M7 -22 Q2 -37 -7 -33 Q1 -31 7 -20Z', 'leaf-light'], ['M7 -22 Q12 -38 21 -33 Q13 -31 7 -20Z', 'leaf-light'],
  ['M7 -22 Q18 -22 20 -10 Q14 -18 7 -20Z', 'leaf-dark'], ['M7 -22 Q-3 -21 -5 -10 Q0 -18 7 -20Z', 'leaf-dark'],
];
function palm(g, x, y, s, flip) {
  const p = el(g, 'g', { transform: `translate(${x} ${y}) scale(${flip ? -s : s} ${s})` });
  el(p, 'path', { d: 'M-1.5 0 Q1 -12 6 -22 L8.5 -21 Q4 -11 2.5 0Z', class: 'trunk' });
  for (const [d, c] of LEAVES) el(p, 'path', { d, class: c });
}

function hill(g, x, y, w, h) {
  el(g, 'path', { d: `M${x - w} ${y} C${x - w * 0.6} ${y - h * 0.5} ${x - w * 0.4} ${y - h} ${x} ${y - h} C${x + w * 0.45} ${y - h} ${x + w * 0.65} ${y - h * 0.4} ${x + w} ${y} Q${x} ${y + w * 0.28} ${x - w} ${y}Z`, class: 'hill' });
  el(g, 'path', { d: `M${x - w} ${y} C${x - w * 0.6} ${y - h * 0.5} ${x - w * 0.4} ${y - h} ${x} ${y - h} C${x - w * 0.05} ${y - h * 0.55} ${x - w * 0.25} ${y - h * 0.2} ${x - w * 0.2} ${y + w * 0.13} Q${x - w * 0.7} ${y + w * 0.1} ${x - w} ${y}Z`, class: 'hill-light' });
}

function lighthouse(g, x, y, s) {
  const p = el(g, 'g', { transform: `translate(${x} ${y}) scale(${s})` });
  el(p, 'path', { d: 'M0 -45 L-52 -58 L-52 -34Z M0 -45 L52 -58 L52 -34Z', class: 'beam' });
  el(p, 'ellipse', { cx: 0, cy: 0, rx: 12, ry: 4, class: 'leaf-dark' });
  el(p, 'path', { d: 'M-8 0 L-5.5 -38 L5.5 -38 L8 0 Q0 4 -8 0Z', class: 'tower' });
  el(p, 'path', { d: 'M-7.3 -10 L-6.6 -20 L6.6 -20 L7.3 -10Z M-6 -29 L-5.5 -38 L5.5 -38 L6 -29Z', class: 'stripe' });
  el(p, 'rect', { x: -4.5, y: -49, width: 9, height: 11, class: 'lamp' });
  el(p, 'path', { d: 'M-7 -49 L0 -57 L7 -49Z', class: 'roof' });
  el(p, 'rect', { x: -7.5, y: -39.5, width: 15, height: 2.5, class: 'roof' });
}

// The boat that marks where the student is.
function drawBoat(g) {
  el(g, 'ellipse', { cx: 37, cy: 65, rx: 37, ry: 7, class: 'wake' });
  el(g, 'path', { d: 'M37 2H40V52H37Z', class: 'trunk' });
  el(g, 'path', { d: 'M42 6C58 18 66 32 67 46H42Z', class: 'sail' });
  el(g, 'path', { d: 'M35 12C31 28 22 40 11 46H35Z', class: 'jib' });
  el(g, 'path', { d: 'M3 50H70C68 58 64 64 58 67H18C10 64 5 58 3 50Z', class: 'hull' });
  el(g, 'path', { d: 'M3 50H70L69 54.500H4.500Z', class: 'rail' });
}

function drawArt(g, id, stage, R) {
  const art = el(g, 'g', { class: 'isle-art' }), Y = R * 0.52, k = (id * 1.37) % 6.2832;
  const shape = (scale, dy, c) => el(art, 'path', { d: coast(R, Y, k, scale, dy), class: c });
  if (stage === 0) { shape(1.18, 0, 'reef'); shape(0.85, 0, 'reef-top'); } else {
    shape(1.5, 8, 'shoal'); shape(1.26, 8, 'shallow'); shape(1.09, 8, 'surf'); shape(1, 7, 'cliff'); shape(1, 0, 'beach');
    if (stage > 1) { shape(0.76, 0, 'grass-edge'); shape(0.76, -5, 'grass'); }
    if (stage === 1) palm(art, R * 0.15, 2, R / 42);
    if (stage === 2) { palm(art, -R * 0.32, -3, R / 46, true); palm(art, R * 0.2, 2, R / 40); }
    if (stage >= 3) { hill(art, -R * 0.16, -3, R * 0.42, R * 0.62); if (id % 2) hill(art, R * 0.22, 1, R * 0.3, R * 0.38); palm(art, -R * 0.5, 4, R / 56, true); }
    if (stage === 3) palm(art, R * 0.38, 3, R / 46);
    if (stage === 4) lighthouse(art, R * 0.36, 1, R / 48);
  }
}

// One island on its own. With a chapter's id it has the same coast as on the map.
export function drawStage(svg, stage, id = 3) {
  svg.setAttribute('viewBox', '-72 -62 144 112');
  svg.setAttribute('aria-hidden', 'true');
  svg.classList.add('sea-art');
  svg.classList.add(`stage-${stage}`);
  drawArt(svg, id, stage, 44);
}

function drawIsland(svg, o, s, font, line) {
  const g = el(svg, 'g', { class: `isle stage-${s.stage}`, transform: `translate(${s.x} ${s.y})` });
  drawArt(g, o.unit_id, s.stage, s.r);
  const l = s.label, t = el(g, 'g', { class: 'isle-label', transform: `translate(${l.x - s.x} ${l.y - s.y})` });
  el(t, 'rect', { width: l.w, height: l.h });
  l.lines.forEach((text, i) => el(t, 'text', { x: l.w / 2, y: 2 + line * (i + 0.76), 'text-anchor': 'middle', 'font-size': font }, text));
  return g;
}

// A smooth line through the stops, one curve per leg.
function legs(stops, width) {
  const p = i => stops[Math.min(Math.max(i, 0), stops.length - 1)], keep = x => Math.min(Math.max(x, 14), width - 14);
  return stops.slice(1).map((b, i) => {
    const a = stops[i], before = p(i - 1), after = p(i + 2);
    return `M${a.x} ${a.y} C${keep(a.x + (b.x - before.x) / 5)} ${a.y + (b.y - before.y) / 5} ${keep(b.x - (after.x - a.x) / 5)} ${b.y - (after.y - a.y) / 5} ${b.x} ${b.y}`;
  });
}

const touches = (a, b, m = 6) => a.x < b.x + b.w + m && b.x < a.x + a.w + m && a.y < b.y + b.h + m && b.y < a.y + a.h + m;
function drawWaves(svg, plan, boat) {
  const taken = plan.stops.flatMap(s => [s.body, s.label]).concat(boat || []);
  let seed = 7;
  const next = n => (seed = (seed * 73 + 41) % 1009) % n;
  for (let y = 24; y < plan.height - 16; y += 34) for (const x of [next(plan.width - 40) + 6, -60 - next(240), plan.width + 30 + next(240)]) {
    if (!taken.some(b => touches({ x, y: y - 8, w: 28, h: 10 }, b))) el(svg, 'path', { d: `M${x} ${y} q7 -7 14 0 q7 -7 14 0`, class: 'wave' });
  }
}

const drawn = new WeakMap();

// Redrawing replaces the buttons, so note which one had the keyboard and hand it back.
function keepFocus(host) {
  const unit = host.contains(document.activeElement) && document.activeElement.dataset.unit;
  return () => { if (unit) host.querySelector(`[data-unit="${unit}"]`)?.focus({ preventScroll: true }); };
}

// `current` and `next` are unit ids. Drawing again into the same svg animates what changed.
export function renderSea(svg, { islands, current, next, layout, onPick, selected = next ?? current }) {
  const plan = planSea(islands, layout), sea = SEAS[layout], before = drawn.get(svg), index = id => islands.findIndex(o => o.unit_id === id);
  let frame = svg.parentElement;
  if (!frame.classList.contains('sea-frame')) { frame = document.createElement('div'); frame.className = 'sea-frame'; svg.replaceWith(frame); frame.append(svg); }
  const refocus = keepFocus(frame);
  frame.querySelector('.sea-stops')?.remove();
  svg.replaceChildren();
  svg.setAttribute('viewBox', `0 0 ${plan.width} ${plan.height}`);
  svg.setAttribute('aria-hidden', 'true');
  svg.classList.add('sea-art');

  const to = index(next), at = index(current) < 0 ? Math.max(to, 0) : index(current);
  const spot = islands.length && (to >= 0 || index(current) >= 0) ? berth(plan, at, to < 0 ? at : to) : null;
  drawWaves(svg, plan, spot);
  legs(plan.stops, plan.width).forEach((d, i) => {
    const gold = to >= 0 && i >= Math.min(at, to) && i < Math.max(at, to);
    el(svg, 'path', { d, class: gold ? 'route route-next' : 'route' });
  });

  const buttons = document.createElement('div'), marks = new Map();
  buttons.className = 'sea-stops';
  const select = id => marks.forEach(({ g, b }, key) => { g.classList.toggle('picked', key === id); b.setAttribute('aria-pressed', key === id); });
  islands.forEach((o, i) => {
    const s = plan.stops[i], g = drawIsland(svg, o, s, sea.font, sea.line), was = before?.stages.get(o.unit_id);
    if (was != null && was < s.stage) g.classList.add('grew');
    const left = Math.min(s.body.x, s.label.x), right = Math.max(s.body.x + s.body.w, s.label.x + s.label.w), bottom = s.label.y + s.label.h;
    const b = html(buttons, 'button', { type: 'button', className: 'sea-stop' });
    b.setAttribute('aria-label', describe(o) + (i === at && index(current) >= 0 ? ', you are here' : '') + (i === to ? ', next stop' : ''));
    b.dataset.unit = o.unit_id;
    Object.assign(b.style, { left: `${left / plan.width * 100}%`, top: `${s.body.y / plan.height * 100}%`, width: `${(right - left) / plan.width * 100}%`, height: `${(bottom - s.body.y) / plan.height * 100}%` });
    b.addEventListener('pointerenter', () => g.classList.add('hot'));
    b.addEventListener('pointerleave', () => g.classList.remove('hot'));
    b.addEventListener('click', () => { select(o.unit_id); onPick?.(o); });
    marks.set(o.unit_id, { g, b });
  });

  if (spot) {
    const place = s => `translate(${s.x.toFixed(1)}px, ${s.y.toFixed(1)}px)`;
    const moved = before?.spot && before.layout === layout && islands.some(o => o.unit_id === before.current) && before.current !== islands[at].unit_id;
    const boat = el(svg, 'g', { class: 'boat' }), scale = spot.w / BOAT;
    drawBoat(el(boat, 'g', { transform: spot.flip ? `translate(${spot.w} 0) scale(${-scale} ${scale})` : `scale(${scale})` }));
    if (moved) { boat.style.transform = place(before.spot); boat.getBoundingClientRect(); }
    boat.style.transform = place(spot);
  }
  frame.append(buttons);
  select(selected);
  refocus();
  drawn.set(svg, { layout, spot, current: islands[at]?.unit_id, stages: new Map(islands.map(o => [o.unit_id, o.stage || 0])) });
  return { select, plan, at, to, spot };
}

export function renderList(host, { islands, current, next, onPick, subject = '', selected = next ?? current }) {
  const refocus = keepFocus(host);
  host.replaceChildren();
  const table = html(host, 'table', { className: 'table sea-table' });
  html(table, 'caption', { className: 'hidden' }, `${subject} chapters`.trim());
  const head = html(html(table, 'thead', {}), 'tr', {});
  for (const t of ['Chapter', 'Stage', 'Right lately', 'Tried']) html(head, 'th', { scope: 'col' }, t);
  const body = html(table, 'tbody', {});
  const select = id => body.querySelectorAll('button').forEach(b => b.setAttribute('aria-pressed', b.dataset.unit === String(id)));
  for (const o of islands) {
    const row = html(body, 'tr', {}), name = html(row, 'th', { scope: 'row' }), b = html(name, 'button', { type: 'button', className: 'link' }, o.name);
    b.dataset.unit = o.unit_id;
    b.setAttribute('aria-pressed', o.unit_id === selected);
    b.addEventListener('click', () => { select(o.unit_id); onPick?.(o); });
    if (o.unit_id === next) html(name, 'span', { className: 'tag tag-next' }, 'Next stop');
    if (o.unit_id === current) html(name, 'span', { className: 'tag' }, 'You are here');
    html(row, 'td', {}, STAGES[o.stage || 0]);
    html(row, 'td', {}, o.accuracy == null ? 'None yet' : `${o.accuracy}%`);
    html(row, 'td', {}, String(o.tries || 0));
  }
  refocus();
}

const VIEW = 'wp-sea-view';
const recall = () => { try { return localStorage.getItem(VIEW); } catch { return null; } };
const remember = v => { try { localStorage.setItem(VIEW, v); } catch { /* storage is off; the switch still works for this visit */ } };

// The whole panel: heading, lit count, map or list switch, and the scrolling sea.
// Options are those of renderSea plus `subject`, `level` (the heading level, 1 unless set) `tools` (an element for the heading row) and `exams` (one above it).
export function mountSea(host, options) {
  let o = options, layout = null, map = null, list = recall() === 'list';
  host.classList.add('sea');
  host.replaceChildren();
  const head = html(host, 'div', { className: 'sea-head' }), words = html(head, 'div', {});
  const title = html(words, `h${o.level || 1}`, { className: 'sea-title' }), count = html(words, 'p', { className: 'sea-count' });
  if (o.exams) host.prepend(o.exams); // the switch between JEE Main and Advanced
  if (o.tools) { head.classList.add('with-tools'); head.append(o.tools); }
  const flip = html(head, 'button', { type: 'button', className: 'btn sea-switch' });
  const scroller = html(host, 'div', { className: 'sea-scroll' }), frame = html(scroller, 'div', { className: 'sea-frame' });
  const svg = el(frame, 'svg', {}), table = html(host, 'div', { className: 'sea-list' });

  const pick = island => { o = { ...o, selected: island.unit_id }; map?.select(island.unit_id); o.onPick?.(island); };
  // Opens at the student's island, with the next stop in view as well when both fit.
  const centre = () => {
    const p = map?.plan, here = p?.stops[map.at];
    if (!here || (map.to < 0 && !map.spot)) { scroller.scrollTop = 0; return; }
    const scale = svg.clientWidth / p.width, room = scroller.clientHeight, ends = [here, p.stops[map.to] || here];
    const top = Math.min(...ends.map(s => s.body.y)) * scale, bottom = Math.max(...ends.map(s => s.label.y + s.label.h)) * scale;
    scroller.scrollTop = bottom - top < room - 20 ? (top + bottom - room) / 2 : here.y * scale - room / 2;
  };
  const centreList = () => {
    const row = table.querySelector('[aria-pressed="true"]')?.getBoundingClientRect(), box = table.getBoundingClientRect();
    table.scrollTop = row ? table.scrollTop + row.top - box.top - box.height / 2 : 0;
  };
  const draw = () => { map = renderSea(svg, { ...o, layout, onPick: pick }); };
  const show = () => {
    title.textContent = o.subject || '';
    const lit = o.islands.filter(i => i.stage === 4).length;
    count.textContent = `${lit} of ${o.islands.length} islands lit`;
    flip.textContent = list ? 'Show as map' : 'Show as list';
    scroller.hidden = list; table.hidden = !list;
    host.classList.toggle('as-list', list);
    renderList(table, { ...o, onPick: pick });
  };
  const fit = () => {
    if (list || !scroller.clientWidth) return;
    const want = o.layout || seaLayoutFor(scroller.clientWidth);
    if (want !== layout) { layout = want; draw(); centre(); }
  };
  flip.addEventListener('click', () => { list = !list; remember(list ? 'list' : 'map'); show(); fit(); if (list) centreList(); else centre(); });
  const watch = new ResizeObserver(fit);
  watch.observe(host);
  show(); fit();
  if (list) centreList();
  return {
    update(changes) {
      const moved = ['current', 'next'].some(k => k in changes && changes[k] !== o[k]);
      o = { ...o, ...(moved && { selected: undefined }), ...changes };
      show();
      if (layout) draw();
      if (moved) { if (list) centreList(); else centre(); }
    },
    destroy() { watch.disconnect(); },
  };
}
