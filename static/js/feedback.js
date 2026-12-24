// The marked answer and its worked solution. Used in practice and by the sample question on the front page.
import { make, rich, drawMaths } from './question.js';

// Some Advanced questions have several right answers, such as ABD. Picking only right ones, but not all, is partly right.
export function verdictFor(value, answer, right) {
  if (right) return 'Correct.';
  const letters = /^[A-D]{2,}$/.test(answer) ? [...answer] : null;
  const words = letters ? `The answers are ${letters.slice(0, -1).join(', ')} and ${letters.at(-1)}.` : `The answer is ${answer}.`;
  return `${letters && value && [...value].every(l => answer.includes(l)) ? 'Partly right' : 'Not quite'}. ${words}`;
}

// Marks the options in words as well as colour, then shows the working below them.
export async function reveal(card, { value, right, answer, solution_html: solution, verdict }, ...extra) {
  const several = /^[A-D]{2,}$/.test(answer || '');
  for (const b of card.querySelectorAll('.opt')) {
    const letter = b.dataset.value, mine = Boolean(value) && value.includes(letter), correct = Boolean(answer) && answer.includes(letter);
    b.disabled = true;
    b.removeAttribute('aria-pressed');
    b.classList.toggle('good', correct);
    b.classList.toggle('bad', mine && !correct);
    if (correct || mine) b.append(make('b', {}, !correct ? 'Your answer' : several && !mine ? 'Also correct' : 'Correct'));
  }
  verdict ??= verdictFor(value, answer, right);
  const working = make('div', { className: 'working', 'data-feedback': '' }, make('p', {}, make('b', {}, verdict)));
  working.append(solution ? rich(solution, 'q-solution') : make('p', {}, 'There is no worked solution for this one.'), ...extra);
  card.append(working);
  await drawMaths(card);
  return verdict;
}
