// The front page: a sample question that needs no account, and the five stages of an island.
import { drawStage } from './sea.js';
import { make, rich, figureCredit, optionButtons, drawMaths, showWhenDrawn } from './question.js';
import { reveal } from './feedback.js';

const q = JSON.parse(document.querySelector('#sample-data').textContent);
const card = make('article', { className: 'q', 'data-card': '' }, make('h2', { className: 'q-name', id: 'sample-name' }, `${q.subject}, ${q.unit}`), rich(q.stem, 'q-stem'));
const said = make('p', { className: 'hidden', role: 'status' });
card.append(said, optionButtons(q.options, 'sample-name', async value => {
  said.textContent = await reveal(card, { value, right: value === q.answer, answer: q.answer, solution_html: q.solution });
}), ...figureCredit(q));
const slot = document.querySelector('[data-slot]');
slot.replaceChildren(card);
showWhenDrawn(slot, drawMaths(card));
for (const svg of document.querySelectorAll('[data-stage]')) drawStage(svg, Number(svg.dataset.stage));

// Reached straight after deleting the account, so nothing of it should stay in this browser.
try {
  if (Date.now() - Number(sessionStorage.getItem('wp-deleting')) < 60_000) for (const key of Object.keys(localStorage)) if (key.startsWith('wp-')) localStorage.removeItem(key);
  for (const key of Object.keys(sessionStorage)) if (key.startsWith('wp-')) sessionStorage.removeItem(key);
} catch { /* nothing is stored */ }
