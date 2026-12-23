// The marked answer and its worked solution. Used in practice and by the sample question on the front page.
import { make, rich, drawMaths } from './question.js';

// Marks the options in words as well as colour, then shows the working below them.
export async function reveal(card, { value, right, answer, solution_html: solution, verdict }, ...extra) {
  for (const b of card.querySelectorAll('.opt')) {
    const mine = b.dataset.value === value, correct = b.dataset.value === answer;
    b.disabled = true;
    b.removeAttribute('aria-pressed');
    b.classList.toggle('good', correct);
    b.classList.toggle('bad', mine && !correct);
    if (correct || mine) b.append(make('b', {}, correct ? 'Correct' : 'Your answer'));
  }
  verdict ??= right ? 'Correct.' : `Not quite. The answer is ${answer}.`;
  const working = make('div', { className: 'working', 'data-feedback': '' }, make('p', {}, make('b', {}, verdict)));
  working.append(solution ? rich(solution, '', 'the solution') : make('p', {}, 'There is no worked solution for this one.'), ...extra);
  card.append(working);
  await drawMaths(card);
  return verdict;
}
