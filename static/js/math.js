// Turns \( \), \[ \] and $$ $$ in question text into maths. KaTeX is fetched only when a page has some.

import { spoken } from './spoken.js';

// Plain TeX commands that the question bank uses and KaTeX does not know.
const OLD_TEX = String.raw`\gdef\eqalign#1{\begin{aligned}#1\end{aligned}}\gdef\matrix#1{\begin{matrix}#1\end{matrix}}\gdef\hfill{}\gdef\buildrel#1\over#2{\mathrel{\mathop{#2}\limits^{#1}}}`;
const macros = {};
// These environments only work on a line of their own; their inner forms draw the same thing anywhere.
const inner = tex => tex.replace(/\\(begin|end)\{align\*?\}/g, '\\$1{aligned}').replace(/\\(begin|end)\{equation\*?\}/g, '');

const MATHS = /\\\(|\\\[|\$\$/;
let ready;

// A browser remembers that a script failed and never asks for the same address again, so each new try has its own.
let failures = 0;
function address(url) {
  if (failures) url.searchParams.set('again', failures);
  return url.href;
}

// Without its styles a formula reads wrong: one half looks like 21. So the styles must be known to be there, and a link
// alone does not say so: one that failed also has a sheet, but an empty one.
const works = link => { try { return link.sheet.cssRules.length > 0; } catch { return false; } };
async function loadStyles() {
  const url = new URL('../katex/katex.min.css', import.meta.url);
  // Pages that are sure to have maths ask for the styles in their head, and scripts wait for those to load or fail.
  const there = [...document.querySelectorAll('link[rel=stylesheet]')].filter(l => new URL(l.href).pathname === url.pathname);
  if (there.some(works)) return;
  there.forEach(l => l.remove());
  const link = Object.assign(document.createElement('link'), { rel: 'stylesheet', href: address(url) });
  await new Promise(done => { link.onload = done; link.onerror = done; document.head.append(link); });
  if (!works(link)) { link.remove(); throw new Error('maths styles did not load'); }
}
async function loadScripts() {
  await import(address(new URL('../katex/katex.min.js', import.meta.url)));
  await import(address(new URL('../katex/auto-render.min.js', import.meta.url)));
}

function load() {
  return ready ??= Promise.all([loadStyles(), loadScripts()]).then(() => {
    if (!window.katex || !window.renderMathInElement) throw new Error('a maths script came back empty');
    window.katex.render(OLD_TEX, document.createElement('span'), { macros, strict: 'ignore' }); // keeps the definitions in `macros`
  }).catch(e => { ready = undefined; failures += 1; throw e; });
}

// Inline maths wider than its line gets its own scroll box, so the page never scrolls sideways. Options that hold such a
// formula first get the whole width, one below the other, which is often enough.
function fit(root) {
  mark(root);
  const tight = [...root.querySelectorAll('.opts:not(.big)')].filter(group => group.querySelector('.math-long'));
  tight.forEach(group => group.classList.add('big'));
  if (tight.length) mark(root);
}
function mark(root) {
  for (const m of root.querySelectorAll('.katex')) {
    if (m.closest('.katex-display')) continue;
    let box = m.parentElement;
    while (box.parentElement && !box.clientWidth) box = box.parentElement; // inline elements report no width
    m.classList.toggle('math-long', [...m.querySelectorAll('.base')].some(b => b.offsetWidth > box.clientWidth));
  }
}
// Runs again when the screen turns, and when a part drawn while hidden is shown.
const sizes = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(seen => seen.forEach(e => fit(e.target)));

// For a few formulas KaTeX writes a style attribute, which our security policy blocks. Setting the same style through
// the element is allowed. The swap lasts for one synchronous call.
function allowingStyles(work) {
  const plain = Element.prototype.setAttribute;
  Element.prototype.setAttribute = function (name, value) { if (name === 'style' && this.style) this.style.cssText = value; else plain.call(this, name, value); };
  try { work(); } finally { Element.prototype.setAttribute = plain; }
}

// KaTeX hides its drawing from screen readers and leaves MathML in its place, which browsers leave out of a button's name.
// Plain words work there and in running text, so they take the MathML's place everywhere.
function say(root) {
  for (const hidden of root.querySelectorAll('.katex-mathml')) {
    const tex = hidden.querySelector('annotation')?.textContent;
    if (tex != null) hidden.textContent = ` ${spoken(tex)} `;
  }
}

// Resolves to false if the maths files did not load; the source text stays readable on the page.
export async function renderMath(root = document.body) {
  if (!MATHS.test(root.textContent)) return true;
  try { await load(); } catch { return false; }
  allowingStyles(() => window.renderMathInElement(root, {
    delimiters: [{ left: '$$', right: '$$', display: true }, { left: '\\[', right: '\\]', display: true }, { left: '\\(', right: '\\)', display: false }],
    throwOnError: false, strict: 'ignore', trust: false, errorColor: 'inherit', macros, preProcess: inner,
  }));
  say(root);
  // The observer reports once at the next layout, before anything is painted, so measuring here would only do it twice.
  // It says nothing about a box it already watches, so a second drawing in the same box starts afresh.
  if (sizes) { sizes.unobserve(root); sizes.observe(root); } else fit(root);
  return true;
}

// The maths files and the fonts for large brackets, symbols, bold and script letters, for questions still to come. The
// browser would only ask for a font when a formula needs it, which is too late if the connection has dropped by then.
export async function loadForLater() {
  try { await load(); } catch { return; } // the next question with maths tries again, and says so if it fails
  await Promise.all(['1em KaTeX_Size3', '1em KaTeX_Size4', '1em KaTeX_AMS', 'bold 1em KaTeX_Main', '1em KaTeX_Caligraphic', '1em KaTeX_Main', 'italic 1em KaTeX_Math', '1em KaTeX_Size1', '1em KaTeX_Size2']
    .map(font => document.fonts?.load(font).catch(() => {})));
}

// The first question on a page stays hidden until its maths is drawn in the right fonts, so nothing jumps.
// On a bad connection it is shown after `most` milliseconds whatever has arrived.
export async function showWhenDrawn(box, drawn, most = 1500) {
  box.classList.add('settling');
  const late = new Promise(done => setTimeout(done, most));
  try {
    await Promise.race([late, Promise.resolve(drawn).then(() => new Promise(done => requestAnimationFrame(done))).then(() => document.fonts?.ready)]);
  } finally { box.classList.remove('settling'); }
}
