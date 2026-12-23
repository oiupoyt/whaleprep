// Turns \( \), \[ \] and $$ $$ in question text into maths. KaTeX is fetched only when a page has some.
const MATHS = /\\\(|\\\[|\$\$/;
let ready;

function load() {
  return ready ??= (async () => {
    const link = Object.assign(document.createElement('link'), { rel: 'stylesheet', href: new URL('../katex/katex.min.css', import.meta.url).href });
    const styled = new Promise(done => { link.onload = done; link.onerror = done; });
    document.head.append(link);
    await import('../katex/katex.min.js');
    await import('../katex/auto-render.min.js');
    await styled;
  })().catch(e => { ready = undefined; throw e; });
}

// Resolves to false if the maths files did not load; the source text stays readable on the page.
export async function renderMath(root = document.body) {
  if (!MATHS.test(root.textContent)) return true;
  try { await load(); } catch { return false; }
  window.renderMathInElement(root, {
    delimiters: [{ left: '$$', right: '$$', display: true }, { left: '\\[', right: '\\]', display: true }, { left: '\\(', right: '\\)', display: false }],
    throwOnError: false, strict: 'ignore', trust: false, errorColor: 'inherit',
  });
  for (const m of root.querySelectorAll('.katex')) {
    if (m.closest('.katex-display')) continue;
    let box = m.parentElement;
    while (box.parentElement && !box.clientWidth) box = box.parentElement; // inline elements report no width
    const room = box.clientWidth;
    if ([...m.querySelectorAll('.base')].some(b => b.offsetWidth > room)) m.classList.add('math-long');
  }
  return true;
}
