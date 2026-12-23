// Turns \( \), \[ \] and $$ $$ in question text into maths. KaTeX is fetched only when a page has some.
const MATHS = /\\\(|\\\[|\$\$/;
let ready;

function load() {
  return ready ??= (async () => {
    const link = Object.assign(document.createElement('link'), { rel: 'stylesheet', href: new URL('../katex/katex.min.css', import.meta.url).href });
    const styled = new Promise((done, fail) => { link.onload = done; link.onerror = () => { link.remove(); fail(new Error('maths styles did not load')); }; });
    document.head.append(link);
    await Promise.all([styled, import('../katex/katex.min.js').then(() => import('../katex/auto-render.min.js'))]);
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

// Resolves to false if the maths files did not load; the source text stays readable on the page.
export async function renderMath(root = document.body) {
  if (!MATHS.test(root.textContent)) return true;
  try { await load(); } catch { return false; }
  window.renderMathInElement(root, {
    delimiters: [{ left: '$$', right: '$$', display: true }, { left: '\\[', right: '\\]', display: true }, { left: '\\(', right: '\\)', display: false }],
    throwOnError: false, strict: 'ignore', trust: false, errorColor: 'inherit',
  });
  fit(root);
  sizes?.observe(root);
  return true;
}
