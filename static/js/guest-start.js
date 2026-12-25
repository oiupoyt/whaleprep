// The guest practice start: next stop, mistakes and chapters from this device.
import { createStore, keyFor, islands, nextStop, due } from './guest-store.js';
import { STAGES } from './sea.js';

const $ = sel => document.querySelector(sel);
const data = JSON.parse($('#guest-data').textContent), units = data.units;
const store = (() => { try { return createStore(globalThis.localStorage, keyFor(data.exam)); } catch { return createStore(null); } })();
const state = store.read(), now = Date.now();
const next = nextStop(units, state.tries, now), count = due(state.retries, now);

const notice = $('[data-store-notice]'), words = store.notice();
notice.textContent = words;
notice.hidden = !words;

$('[data-next-title]').textContent = next ? `Next stop: ${next.unit}` : 'Pick a chapter';
$('[data-next-reason]').textContent = next ? next.reason : '';
$('[data-next-start]').href = next ? `/guest/practice?unit=${next.unit_id}` : `/guest/practice${location.search}`;

const retry = $('[data-retry]'), note = $('[data-due-note]');
if (count) {
  retry.hidden = false;
  if (data.exam === 'neet') retry.href = '/guest/practice?exam=neet&retry';
  retry.textContent = `Retry ${count} ${count === 1 ? 'mistake' : 'mistakes'}`;
  note.textContent = 'Right twice clears each one.';
} else {
  retry.hidden = true;
  note.textContent = 'Nothing to retry today. Questions you get wrong come back here the next day.';
}

const table = new Map(islands(units, state.tries).map(o => [o.unit_id, o]));
for (const link of document.querySelectorAll('[data-unit]')) {
  const info = table.get(Number(link.dataset.unit));
  if (info) link.querySelector('[data-progress]').textContent = info.accuracy == null ? STAGES[info.stage] : `${STAGES[info.stage]}, ${info.accuracy}% right lately`;
}
