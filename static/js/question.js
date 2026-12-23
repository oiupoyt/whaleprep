// Drawing a bank question: text, figures, options and the number box. Shared by the exam, practice and the front page.
import { renderMath } from './math.js';

export const LETTERS = ['A', 'B', 'C', 'D'];
// Single keys can be turned off on the account page: speech input and stray presses can set them off.
export const singleKeys = () => !document.querySelector('.app[data-no-keys]');
// The worked solutions name options by letter; the exam itself numbers them. Either key picks.
export const optionForKey = key => (key.length === 1 && singleKeys() ? Math.max(LETTERS.indexOf(key.toUpperCase()), '1234'.indexOf(key)) : -1);

export function make(tag, props = {}, ...children) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) if (k in e) e[k] = v; else e.setAttribute(k, v);
  e.append(...children);
  return e;
}

// Reads a typed number. Phone keyboards differ: some give a comma for the point, or a long minus.
// A comma before exactly three digits may separate thousands, as in 1,234, so it is never guessed at.
export function readNumber(typed) {
  const text = typed.trim();
  if (/,\d{3}(?!\d)/.test(text) || /,.*,/.test(text)) return { value: '', problem: 'Type the number without commas.' };
  const value = text.replace(',', '.').replace(/[\u2212\u2013]/g, '-').replace(/^\+/, '').replace(/\.$/, '').replace(/^(-?)\./, '$10.');
  return /^-?\d+(\.\d+)?$/.test(value) ? { value, problem: '' } : { value: '', problem: text && 'Not a number yet, so it is not saved.' };
}

// The start of a question as plain text with its maths, cut between words. Maths counts as roughly its drawn width.
const WORD = /(?:\$\$[\s\S]*?\$\$|\\\([\s\S]*?\\\)|\\\[[\s\S]*?\\\]|\S)+/g, FORMULA = /\$\$([\s\S]*?)\$\$|\\\[([\s\S]*?)\\\]|\\\(([\s\S]*?)\\\)/g;
export function openingWords(text, most) {
  const kept = [];
  let length = -1;
  for (const [word] of text.matchAll(WORD)) {
    const width = word.replace(FORMULA, (_, a, b, c) => 'x'.repeat(Math.min(12, Math.ceil((a ?? b ?? c).length / 3)))).length;
    if (kept.length && length + 1 + width > most) return `${kept.join(' ')} \u2026`;
    kept.push(word.replace(FORMULA, (_, a, b, c) => `\\(${a ?? b ?? c}\\)`));
    length += 1 + width;
  }
  return kept.join(' ');
}
export function stemStart(html, most = 90) {
  const { body } = new DOMParser().parseFromString(html.replace(/<(?:br|\/p|\/div|\/li|\/td|\/th)\b/gi, ' $&'), 'text/html');
  // Text alone would turn 10 to the power 19 into 1019.
  for (const e of body.querySelectorAll('sup, sub')) {
    const text = e.textContent, maths = text.replace(FORMULA, (_, a, b, c) => a ?? b ?? c);
    const tex = maths !== text ? maths : /[\\{}$%#&_^~]/.test(text) ? null : `\\text{${text}}`;
    if (tex) e.replaceWith(`\\({}${e.tagName === 'SUP' ? '^' : '_'}{${tex}}\\)`);
  }
  return openingWords(body.textContent, most) || 'A question with a figure';
}

// Bank HTML is cleaned by the server. Parsing it apart from the page means nothing loads before we listen for failures.
export function rich(html, className, name) {
  const e = make('div', { className: `rich ${className}`.trim() });
  e.append(...new DOMParser().parseFromString(html, 'text/html').body.childNodes);
  // Read aloud, 10 to the power 19 would otherwise be "1019".
  for (const raised of e.querySelectorAll('sup, sub')) raised.prepend(make('span', { className: 'hidden' }, raised.tagName === 'SUP' ? ' superscript ' : ' sub '));
  for (const img of e.querySelectorAll('img')) {
    if (!img.alt) img.alt = `Figure for ${name}`;
    img.addEventListener('error', () => {
      if (img.hidden) return;
      img.hidden = true;
      img.after(make('span', { className: 'figure-gone' }, 'Figure did not load'));
      const card = img.closest('[data-card]');
      if (card) figureHelp(card).hidden = false;
    });
  }
  return e;
}

// One notice per card, because a retry button cannot sit inside an option button.
function figureHelp(card) {
  const old = card.querySelector('[data-figures]');
  if (old) return old;
  const again = make('button', { type: 'button', className: 'btn' }, 'Try again');
  const box = make('p', { className: 'notice bad', 'data-figures': '' }, make('b', {}, 'Figure did not load. '), 'Check your connection. ', again);
  again.addEventListener('click', () => {
    box.hidden = true;
    for (const gone of card.querySelectorAll('.figure-gone')) {
      const img = gone.previousElementSibling, url = new URL(img.src);
      url.searchParams.set('again', Date.now());
      gone.remove(); img.hidden = false; img.src = url.href;
    }
  });
  card.prepend(box);
  return box;
}

// NTA's own figures carry its name, once for each question. Gives nothing to show for any other figure.
export function figureCredit({ stem, options }) {
  const theirs = [stem, ...(options || [])].some(html => /<img\b[^>]*\ssrc="\/static\/qimg\/nta\//.test(html));
  return theirs ? [make('p', { className: 'q-credit' }, 'Figure: National Testing Agency, Government of India')] : [];
}

export function optionButtons(options, labelledBy, onPick) {
  const group = make('div', { className: 'opts', role: 'group', 'aria-labelledby': labelledBy });
  options.forEach((html, n) => {
    const text = make('span'), b = make('button', { type: 'button', className: 'opt', 'data-value': LETTERS[n] }, make('i', {}, LETTERS[n]), text);
    text.append(rich(html, '', `option ${LETTERS[n]}`));
    // Browsers leave tables out of a button's name, so here they are only a layout, with pauses between the cells.
    for (const table of text.querySelectorAll('table')) {
      table.setAttribute('role', 'none');
      const cells = [...table.querySelectorAll('th, td')];
      cells.slice(0, -1).forEach(cell => cell.append(make('span', { className: 'pause' }, cell.nextElementSibling ? ', ' : '; ')));
    }
    b.addEventListener('click', () => onPick(LETTERS[n], b));
    group.append(b);
  });
  return group;
}

// The iPhone decimal keypad has no minus, hence the sign button. onChange gets '' while the text is not a number.
export function numberBox(id, onChange) {
  const input = make('input', { type: 'text', id: `num-${id}`, inputMode: 'decimal', autocomplete: 'off', maxLength: 20, 'aria-describedby': `help-${id}`, enterKeyHint: 'done' });
  const sign = make('button', { type: 'button', className: 'btn', 'aria-label': 'Change sign' }, '+/\u2212');
  const change = () => onChange(readNumber(input.value).value);
  input.addEventListener('beforeinput', e => { if (e.inputType === 'insertText' && /[^\d.,+\u2212\u2013-]/.test(e.data || '')) e.preventDefault(); });
  input.addEventListener('input', change);
  sign.addEventListener('click', () => {
    if (input.readOnly || input.disabled) return;
    const v = input.value.trim().replace(/^[\u2212\u2013]/, '-');
    input.value = v.startsWith('-') ? v.slice(1) : `-${v}`; change(); input.focus();
  });
  return make('div', { className: 'q-number' }, make('label', { htmlFor: input.id }, 'Your answer'), input, sign, make('small', { id: `help-${id}`, role: 'status' }));
}

// Draws the maths in one card and, if the maths files are missing, says so with a way to try again.
export async function drawMaths(card) {
  if (await renderMath(card)) return;
  if (card.querySelector('[data-maths-help]')) return;
  const again = make('button', { type: 'button', className: 'btn' }, 'Try again');
  const box = make('p', { className: 'notice bad', 'data-maths-help': '' }, make('b', {}, 'Maths did not load, so it shows as code. '), again);
  again.addEventListener('click', async () => { if (await renderMath(card)) box.remove(); });
  card.prepend(box);
}
