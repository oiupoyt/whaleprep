// Turns \( \), \[ \] and $$ $$ in question text into maths. KaTeX is fetched only when a page has some.

import { spoken } from './spoken.js';

// Plain TeX commands that the question bank uses and KaTeX does not know.
const OLD_TEX = String.raw`\gdef\eqalign#1{\begin{aligned}#1\end{aligned}}\gdef\matrix#1{\begin{matrix}#1\end{matrix}}\gdef\hfill{}\gdef\buildrel#1\over#2{\mathrel{\mathop{#2}\limits^{#1}}}`;
const macros = {};
// These environments only work on a line of their own; their inner forms draw the same thing anywhere.
const inner = tex => tex.replace(/\\(begin|end)\{align\*?\}/g, '\\$1{aligned}').replace(/\\(begin|end)\{equation\*?\}/g, '');

const MATHS = /\\\(|\\\[|\$\$/;
let ready;

function load() {
  return ready ??= (async () => {
    // Pages that are sure to have maths already ask for these files in their head.
    const href = new URL('../katex/katex.min.css', import.meta.url).href, there = [...document.querySelectorAll('link[rel=stylesheet]')].find(l => l.href === href);
    const link = there || Object.assign(document.createElement('link'), { rel: 'stylesheet', href });
    const styled = there?.sheet ? null : new Promise((done, fail) => { link.onload = done; link.onerror = () => { link.remove(); fail(new Error('maths styles did not load')); }; });
    if (!there) document.head.append(link);
    await Promise.all([styled, import('../katex/katex.min.js').then(() => import('../katex/auto-render.min.js'))]);
    window.katex.render(OLD_TEX, document.createElement('span'), { macros, strict: 'ignore' }); // keeps the definitions in `macros`
  })().catch(e => { ready = undefined; throw e; });
}

// Inline maths wider than its line gets its own scroll box, so the page never scrolls sideways.
function fit(root) {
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
  if (sizes) sizes.observe(root); else fit(root);
  return true;
}

// The first question on a page stays hidden until its maths is drawn in the right fonts, so nothing jumps.
// On a bad connection it is shown after `most` milliseconds whatever has arrived.
export async function showWhenDrawn(box, drawn, most = 1500) {
  box.classList.add('settling');
  const late = new Promise(done => setTimeout(done, most));
  await Promise.race([late, Promise.resolve(drawn).then(() => new Promise(done => requestAnimationFrame(done))).then(() => document.fonts?.ready)]);
  box.classList.remove('settling');
}
