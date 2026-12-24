// The result page: every question, opened one at a time, with what was answered and the working.
import { make, rich, figureCredit, sourceLine, optionButtons } from './question.js';
import { reveal } from './feedback.js';
import { shareBox } from './share.js';

const $ = sel => document.querySelector(sel);
const { attempt, num_max: limit, questions } = JSON.parse($('#result-data').textContent);
const WORDS = { right: 'Right', wrong: 'Wrong', blank: 'Not answered', not_marked: 'Not marked' };
const signed = n => (n > 0 ? `+${n}` : String(n).replace('-', '\u2212'));

// Whether today's answer would mark this one the same way. The server allows small rounding in answers that are not whole.
function agrees(q) {
  if (q.answer == null || !['right', 'wrong'].includes(q.outcome)) return true;
  const a = Number(q.answer), v = Number(q.value);
  const same = q.kind === 'mcq' ? q.value === q.answer : Number.isInteger(a) ? a === v : Math.abs(a - v) <= Math.max(Math.abs(a) * 0.001, 0.005) + 1e-9;
  return same === (q.outcome === 'right');
}

function verdict(q) {
  if (!agrees(q)) return `The answer is now ${q.answer}.`;
  if (q.outcome === 'right') return 'Correct.';
  if (q.outcome === 'wrong') return q.answer == null ? 'Not quite.' : `Not quite. The answer is ${q.answer}.`; // marked, then dropped from the bank
  if (q.outcome === 'blank') return q.answer == null ? 'You left this blank.' : `You left this blank. The answer is ${q.answer}.`;
  if (q.answer == null) return 'Not marked. The answer could not be checked, so it does not count.';
  return `Not marked. Only the first ${limit} number answers in each subject count. The answer is ${q.answer}.`;
}

function fill(box, q, i) {
  const name = `ask-${q.id}`, card = make('div', { className: 'q', 'data-card': '' }, make('p', { className: 'q-name', id: name }, `${q.subject}, ${q.unit}`), ...sourceLine(q), rich(q.stem, 'q-stem'));
  if (q.kind === 'mcq') card.append(optionButtons(q.options, name, () => {}));
  else card.append(make('p', {}, q.value ? `Your answer: ${q.value}` : 'No answer given.'));
  card.append(...figureCredit(q));
  box.append(card);
  reveal(card, { value: q.value, right: q.outcome === 'right', answer: q.answer, solution_html: q.solution, verdict: verdict(q) },
    ...(agrees(q) ? [] : [make('p', {}, 'The answer to this question was corrected after you sat this paper. Your score has not changed.')]));
}

const rows = questions.map((q, i) => {
  const body = make('div', { className: 'ask-body' });
  const row = make('details', {}, make('summary', {}, make('b', {}, String(i + 1)), make('span', { className: 'ask-unit' }, q.unit), make('span', { className: `ask-mark ${q.outcome}` }, WORDS[q.outcome]), make('span', { className: 'ask-marks' }, signed(q.marks))), body);
  row.addEventListener('toggle', () => { if (row.open && !body.childElementCount) fill(body, q, i); });
  return row;
});
$('[data-questions]').append(...rows);

const filters = $('[data-filters]');
const show = kind => {
  rows.forEach((row, i) => { row.hidden = kind !== 'all' && questions[i].outcome !== kind; });
  for (const b of filters.children) b.setAttribute('aria-pressed', b.dataset.kind === kind);
};
for (const [kind, text] of [['all', 'All'], ['wrong', 'Wrong'], ['blank', 'Not answered'], ['right', 'Right'], ['not_marked', 'Not marked']]) {
  const n = kind === 'all' ? questions.length : questions.filter(q => q.outcome === kind).length;
  if (!n) continue;
  const b = make('button', { type: 'button', className: 'btn', 'data-kind': kind }, `${text} ${n}`);
  b.addEventListener('click', () => show(kind));
  filters.append(b);
}
show('all');

const share = $('[data-share-box]');
shareBox(share, share.dataset.url, 'A JEE Main paper on WhalePrep');

// Answers that missed the end: counted by the exam page as it closed, or still on this device because the page was closed first.
let missed = 0;
try {
  const late = JSON.parse(sessionStorage.getItem('wp-exam-late'));
  if (late?.attempt === attempt) missed += late.late;
  sessionStorage.removeItem('wp-exam-late');
} catch { /* nothing noted */ }
for (const q of questions) try {
  const key = `wp-exam:${attempt}:${q.id}`, kept = localStorage.getItem(key);
  if (kept && JSON.parse(kept).value !== q.value) missed += 1;
  if (kept) localStorage.removeItem(key);
} catch { /* unreadable, so there is nothing to say about it */ }
if (missed) {
  $('[data-late]').textContent = `${missed} ${missed === 1 ? 'answer' : 'answers'} did not reach us in time, so ${missed === 1 ? 'it does' : 'they do'} not count.`;
  $('[data-late]').hidden = false;
}
