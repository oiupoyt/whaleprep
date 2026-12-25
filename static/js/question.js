// Drawing a bank question: text, figures, options and the number box. Shared by the exam, practice and the front page.
import { renderMath, showWhenDrawn, loadForLater } from './math.js';
import { postJson } from './post.js';
export { showWhenDrawn, loadForLater };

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

// A figure shrinks to fit its box until its labels would be too small to read. Past that it is shown larger and slides,
// so one that nearly fits never hides just its edge.
const SMALLEST = 0.6, SLIDING = 0.7;
function fitFigure(box) {
  const img = box.querySelector('img'), style = getComputedStyle(box), room = box.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
  if (!img?.naturalWidth || room <= 0) return;
  if (box.closest('table')) return; // the table slides instead
  const group = box.closest('.opts'), wide = img.naturalWidth * SMALLEST > room + 1;
  img.style.width = wide ? `${Math.ceil(img.naturalWidth * SLIDING)}px` : '';
  box.classList.toggle('wide', wide);
  if (group) {
    if (img.naturalWidth > 300) group.classList.add('big'); // more than half a monitor's column can show
    hint(group, Boolean(group.querySelector('.figure.wide')), 'Slide a picture sideways to see all of it.');
    return;
  }
  hint(box, wide, 'Slide the figure sideways to see all of it.');
  // Reachable by keyboard while there is something to slide to. Inside an option the button already has the focus.
  if (wide) { box.tabIndex = 0; box.setAttribute('role', 'group'); box.setAttribute('aria-label', 'Figure, slides sideways'); } else for (const name of ['tabindex', 'role', 'aria-label']) box.removeAttribute(name);
}
function fitTable(table) {
  const wide = table.scrollWidth > table.clientWidth + 1;
  hint(table, wide, 'Slide the table sideways to see all of it.');
  if (wide) table.tabIndex = 0; else table.removeAttribute('tabindex');
}
function hint(by, needed, words) {
  const inside = by.matches('.opts'), old = inside ? by.querySelector(':scope > .figure-hint') : by.nextElementSibling?.matches('.figure-hint') ? by.nextElementSibling : null;
  if (!needed) old?.remove();
  else if (!old) { const line = make('span', { className: 'figure-hint' }, words); if (inside) by.prepend(line); else by.after(line); }
}
const boxes = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(seen => seen.forEach(({ target }) => (target.matches('table') ? fitTable : fitFigure)(target)));

// Bank HTML is cleaned by the server. Parsing it apart from the page means nothing loads before we listen for failures.
export function rich(html, className) {
  const e = make('div', { className: `rich ${className}`.trim() });
  e.append(...new DOMParser().parseFromString(html, 'text/html').body.childNodes);
  if (className) for (const table of e.querySelectorAll('table')) boxes?.observe(table);
  // Read aloud, 10 to the power 19 would otherwise be "1019".
  for (const raised of e.querySelectorAll('sup, sub')) raised.prepend(make('span', { className: 'hidden' }, raised.tagName === 'SUP' ? ' superscript ' : ' sub '));
  for (const img of e.querySelectorAll('img')) {
    // The bank has no descriptions, and a wrong one would mislead, so this only says that a figure is there.
    if (!img.alt || img.alt === 'Figure') img.alt = 'Figure, no description';
    const box = make('span', { className: 'figure' });
    img.replaceWith(box);
    box.append(img);
    img.addEventListener('load', () => { fitFigure(box); const table = box.closest('table'); if (table && !table.closest('.opt')) fitTable(table); });
    boxes?.observe(box);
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

// Where a question was asked. Hidden until the student wants it, then shown for every question on this device.
const SOURCE = 'wp-source', sourceLines = new Set();
let sourceShown = false;
try { sourceShown = localStorage.getItem(SOURCE) === 'on'; } catch { /* hidden */ }
export function sourceLine(q) {
  if (!q.source) return [];
  const words = make('span', {}), button = make('button', { type: 'button', className: 'q-source-switch' }), line = make('p', { className: 'q-source' }, words, button);
  const draw = () => {
    words.textContent = sourceShown ? q.source : '';
    button.textContent = sourceShown ? 'Hide' : 'Show year and shift';
    button.setAttribute('aria-label', sourceShown ? 'Hide year and shift' : 'Show year and shift');
  };
  button.addEventListener('click', () => {
    sourceShown = !sourceShown;
    try { localStorage.setItem(SOURCE, sourceShown ? 'on' : 'off'); } catch { /* it still works for this visit */ }
    sourceLines.forEach(other => other());
  });
  sourceLines.add(draw);
  draw();
  return [make('div', { className: 'q-tools' }, line, ...reportLink(q))];
}

// A quiet way to say that a question is wrong. One tap sends it, and nothing says who did.
const PROBLEMS = [['answer', 'Wrong answer'], ['solution', 'Wrong solution'], ['text', 'Text or picture is broken']];
function reportLink(q) {
  const open = make('button', { type: 'button', className: 'q-source-switch q-report', 'aria-expanded': 'false' }, 'Report');
  const said = make('p', { role: 'status', className: 'q-report-said' }), box = make('div', { className: 'q-report-box', role: 'group', 'aria-label': 'What is wrong with this question?' });
  box.hidden = true;
  const buttons = PROBLEMS.map(([reason, words]) => {
    const b = make('button', { type: 'button', className: 'btn' }, words);
    b.addEventListener('click', async () => {
      buttons.forEach(other => { other.disabled = true; });
      let ok = false;
      try { ok = (await postJson('/api/report', { qid: q.id, reason })).status === 200; } catch { /* said below */ }
      said.textContent = ok ? 'Thanks. We will check it.' : 'That did not send. Try again.';
      if (!ok) return buttons.forEach(other => { other.disabled = false; });
      box.hidden = true;
      open.remove();
    });
    return b;
  });
  box.append(...buttons);
  open.addEventListener('click', () => {
    box.hidden = !box.hidden;
    open.setAttribute('aria-expanded', String(!box.hidden));
    said.textContent = '';
  });
  return [open, box, said];
}

export function optionButtons(options, labelledBy, onPick) {
  const group = make('div', { className: 'opts', role: 'group', 'aria-labelledby': labelledBy });
  options.forEach((html, n) => {
    const text = make('span'), b = make('button', { type: 'button', className: 'opt', 'data-value': LETTERS[n] }, make('i', {}, LETTERS[n]), text);
    text.append(rich(html, ''));
    // Browsers leave tables out of a button's name, so here they are only a layout, with pauses between the cells.
    for (const table of text.querySelectorAll('table')) {
      table.setAttribute('role', 'none');
      const cells = [...table.querySelectorAll('th, td')];
      cells.slice(0, -1).forEach(cell => cell.append(make('span', { className: 'pause' }, cell.nextElementSibling ? ', ' : '; ')));
    }
    b.addEventListener('click', () => onPick(LETTERS[n], b));
    group.append(b);
  });
  const pictures = [...group.querySelectorAll('.opt')].filter(b => b.querySelector('img'));
  for (const b of pictures) for (const img of b.querySelectorAll('img')) img.alt = 'picture';
  if (pictures.length) {
    const which = pictures.map(b => b.dataset.value), all = which.length === options.length;
    const list = which.length > 1 ? `${which.slice(0, -1).join(', ')} and ${which.at(-1)} are pictures` : `${which[0]} is a picture`;
    const note = make('p', { className: 'hidden', id: `${labelledBy}-pictures` }, `${all ? 'The options are pictures' : `Option${which.length > 1 ? 's' : ''} ${list}`}. ${which.length > 1 ? 'They have' : 'It has'} no description.`);
    group.setAttribute('aria-describedby', note.id);
    group.prepend(note);
  }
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
// True while showWhenDrawn keeps a question back. Nothing may answer a question that cannot be read yet.
export const isHidden = box => box.classList.contains('settling');
// Work that can wait until the page has nothing better to do. Safari has no requestIdleCallback.
export const whenIdle = work => (window.requestIdleCallback ? requestIdleCallback(work, { timeout: 4000 }) : setTimeout(work, 600));

const undrawn = new Map(); // cards whose maths did not load, each with its message
export async function drawMaths(card) {
  if (await renderMath(card)) return;
  if (undrawn.has(card)) return;
  const again = make('button', { type: 'button', className: 'btn' }, 'Try again');
  const box = make('p', { className: 'notice bad', 'data-maths-help': '' }, make('b', {}, 'Maths did not load, so it shows as code. '), again);
  again.addEventListener('click', async () => {
    if (!await renderMath(card)) return;
    // The files are here now, so questions that were prepared without them are put right too.
    for (const [other, message] of undrawn) { message.remove(); if (other !== card) renderMath(other); }
    undrawn.clear();
  });
  undrawn.set(card, box);
  card.prepend(box);
}
