// The guest home: the map and next step kept on this device.
import { make } from './question.js';
import { mountSea, growth } from './sea.js';
import { createStore, keyFor, islands, current, nextStop, week, due } from './guest-store.js';

const $ = sel => document.querySelector(sel);
const data = JSON.parse($('#guest-data').textContent), units = data.units;
const store = (() => { try { return createStore(globalThis.localStorage, keyFor(data.exam)); } catch { return createStore(null); } })();
const subjects = [...new Set(units.map(o => o.subject))];
const exams = $('[data-exams]'), SEEN = `wp-guest-sea${data.exam === 'main' ? '' : `-${data.exam}`}`;
const WORDS = ['Not started. Ten questions will find land.', 'You have landed. Keep going to grow it.', 'Growing.', 'Nearly there. A few more good sessions light the lighthouse.', 'Lighthouse lit. A quick check now and then keeps it on.'];

let seen = null;
try { seen = JSON.parse(sessionStorage.getItem(SEEN)); } catch { /* nothing to compare with */ }
let state = store.read(), table = [], next = null, here = null, grown = [];
let subject = '', kit = null;

function load(remember = true) {
  state = store.read();
  table = islands(units, state.tries);
  next = nextStop(units, state.tries, Date.now());
  here = current(units, state.tries);
  const stages = Object.fromEntries(table.map(o => [o.unit_id, o.stage]));
  grown = seen ? table.filter(o => (seen.stages[o.unit_id] ?? o.stage) < o.stage) : [];
  if (remember) try { sessionStorage.setItem(SEEN, JSON.stringify({ current: here, stages })); } catch { /* nothing to compare with */ }
}

function view(list = table, at = here) {
  const mine = list.filter(o => o.subject === subject), has = id => (mine.some(o => o.unit_id === id) ? id : null);
  return { subject, islands: mine, current: has(at), next: has(next?.unit_id), selected: undefined };
}

function drawWeek() {
  const w = week(state.tries, state.goal, Date.now());
  for (const box of document.querySelectorAll('[data-week]')) {
    const days = make('span', { className: 'week-days', 'aria-hidden': 'true' });
    for (let i = 0; i < w.goal; i++) days.append(make('i', i < w.done ? { className: 'on' } : {}));
    const words = make('span', {}, `${w.done} of ${w.goal}`, box.dataset.week === 'short' ? make('span', { className: 'hidden' }, ' days this week') : ' days this week');
    box.replaceChildren(days, words);
  }
}

function drawDue() {
  const n = due(state.retries, Date.now());
  $('[data-mistakes-label]').textContent = n ? `${n} ${n === 1 ? 'mistake' : 'mistakes'} to retry` : 'Mistakes';
  $('[data-mistakes-note]').textContent = n ? 'Right twice clears each one' : 'Nothing to retry today';
}

function drawNotice() {
  const box = $('[data-store-notice]'), words = store.notice();
  box.textContent = words;
  box.hidden = !words;
}

function drawGrew() {
  const box = $('[data-grew]');
  box.textContent = grown.map(o => growth(o.name, seen.stages[o.unit_id] ?? o.stage, o.stage)).join(' ');
  box.hidden = !grown.length;
}

function show(id, title, why) {
  $('[data-stop]').textContent = title;
  $('[data-why]').textContent = why;
  if (id != null) $('[data-start]').href = `/guest/practice?unit=${id}`;
}

function showNext() {
  if (!next) return show(null, 'Pick a chapter', 'Start with any chapter from the list.');
  show(next.unit_id, `Next stop: ${next.unit}`, next.reason);
}

function pick(o) {
  if (next && o.unit_id === next.unit_id) return showNext();
  const marks = o.accuracy == null ? '' : ` ${o.accuracy}% right lately, from ${o.tries} ${o.tries === 1 ? 'question' : 'questions'}.`;
  show(o.unit_id, o.name, WORDS[o.stage] + marks);
}

const tabs = make('div', { className: 'sea-tabs', role: 'group', 'aria-label': 'Subject' });
for (const name of subjects) {
  const b = make('button', { type: 'button' }, name);
  b.addEventListener('click', () => { subject = name; mark(); kit.update(view()); showNext(); });
  tabs.append(b);
}
const mark = () => { for (const b of tabs.children) b.setAttribute('aria-pressed', b.textContent === subject); };

function drawAll() {
  mark();
  drawWeek();
  drawDue();
  drawNotice();
  drawGrew();
  if (kit) kit.update(view()); else kit = mountSea($('#sea'), { ...view(), tools: tabs, exams, onPick: pick });
  showNext();
  $('#sea').dataset.settled = '';
}

if (data.exam === 'neet') $('[data-mistakes]').href = '/guest/practice?exam=neet&retry';

const dialog = $('#delete-progress');
$('[data-delete]').addEventListener('click', () => dialog.showModal());
$('[data-keep]').addEventListener('click', () => dialog.close());
$('[data-confirm]').addEventListener('click', () => {
  store.clear();
  seen = null;
  grown = [];
  try { sessionStorage.removeItem(SEEN); } catch { /* nothing is stored */ }
  load();
  subject = units.find(o => o.id === next?.unit_id)?.subject ?? subjects[0];
  dialog.close();
  drawAll();
});

load();
subject = grown[0]?.subject ?? units.find(o => o.id === next?.unit_id)?.subject ?? subjects[0];
drawAll();
