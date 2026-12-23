// The front page: a sample question that needs no account, and the five stages of an island.
import { drawStage } from './sea.js';
import { make, rich, optionButtons, drawMaths } from './question.js';
import { reveal } from './feedback.js';

for (const svg of document.querySelectorAll('[data-stage]')) drawStage(svg, Number(svg.dataset.stage));

const q = JSON.parse(document.querySelector('#sample-data').textContent);
const card = make('article', { className: 'q', 'data-card': '' }, make('h2', { className: 'q-name', id: 'sample-name' }, `${q.subject}, ${q.unit}`), rich(q.stem, 'q-stem', 'the sample question'));
const said = make('p', { className: 'hidden', role: 'status' });
card.append(said, optionButtons(q.options, 'sample-name', async value => {
  said.textContent = await reveal(card, q, { value, right: value === q.answer, answer: q.answer, solution_html: q.solution });
}));
document.querySelector('[data-slot]').replaceChildren(card);
drawMaths(card);
