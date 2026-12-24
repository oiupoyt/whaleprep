// The home page: one sea at a time, and the next step beside it.
import { mountSea, growth } from './sea.js';
import { make } from './question.js';

const $ = sel => document.querySelector(sel);
const { islands, next, current } = JSON.parse($('#voyage-data').textContent);
const subjects = [...new Set(islands.map(o => o.subject))], subjectOf = id => islands.find(o => o.unit_id === id)?.subject;
const WORDS = ['Not started. Ten questions will find land.', 'You have landed. Keep going to grow it.', 'Growing.', 'Nearly there. A few more good sessions light the lighthouse.', 'Lighthouse lit. A quick check now and then keeps it on.'];

// What this tab last drew, so a session's result can be seen happening.
const exams = $('[data-exams]'), SEEN = `wp-sea${new URLSearchParams(location.search).get('exam') === 'advanced' ? '-advanced' : ''}`;
let seen = null;
try { seen = JSON.parse(sessionStorage.getItem(SEEN)); } catch { /* nothing to compare with */ }
try { sessionStorage.setItem(SEEN, JSON.stringify({ current, stages: Object.fromEntries(islands.map(o => [o.unit_id, o.stage])) })); } catch { /* the map just will not animate */ }
const grown = seen ? islands.filter(o => seen.stages[o.unit_id] < o.stage) : [];
let subject = grown[0]?.subject ?? subjectOf(next.unit_id) ?? subjects[0];

const tabs = make('div', { className: 'sea-tabs', role: 'group', 'aria-label': 'Subject' });
for (const name of subjects) {
  const b = make('button', { type: 'button' }, name);
  b.addEventListener('click', () => { subject = name; mark(); kit.update(view()); showNext(); });
  tabs.append(b);
}
const mark = () => { for (const b of tabs.children) b.setAttribute('aria-pressed', b.textContent === subject); };

const view = (list = islands, here = current) => {
  const mine = list.filter(o => o.subject === subject), has = id => (mine.some(o => o.unit_id === id) ? id : null);
  return { subject, islands: mine, current: has(here), next: has(next.unit_id), selected: undefined };
};

function show(id, title, why) {
  $('[data-stop]').textContent = title;
  $('[data-why]').textContent = why;
  $('[data-unit-field]').value = id;
}
const showNext = () => show(next.unit_id, `Next stop: ${next.unit}`, next.reason);
function pick(o) {
  if (o.unit_id === next.unit_id) return showNext();
  const marks = o.accuracy == null ? '' : ` ${o.accuracy}% right lately, from ${o.tries} ${o.tries === 1 ? 'question' : 'questions'}.`;
  show(o.unit_id, o.name, WORDS[o.stage] + marks);
}

mark();
const before = seen && (grown.length || seen.current !== current);
const old = before && islands.map(o => ({ ...o, stage: Math.min(o.stage, seen.stages[o.unit_id] ?? o.stage) }));
const kit = mountSea($('#sea'), { ...(before ? view(old, seen.current) : view()), tools: tabs, exams, onPick: pick });
const settled = () => { $('#sea').dataset.settled = ''; };
if (before) setTimeout(() => { kit.update(view()); settled(); }, 500); else settled();
if (grown.length) {
  const box = $('[data-grew]');
  box.textContent = grown.map(o => growth(o.name, seen.stages[o.unit_id], o.stage)).join(' ');
  box.hidden = false;
}
