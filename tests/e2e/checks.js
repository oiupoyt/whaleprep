// Page checks for test_everything.py. Evaluated in the page; returns a list of problems.
() => {
  const problems = [], modal = document.querySelector('dialog[open]') || document.querySelector('[aria-modal="true"]');
  const parse = c => { const m = c.match(/[\d.]+/g)?.map(Number); return m ? [m[0], m[1], m[2], m[3] ?? 1] : [0, 0, 0, 0]; };
  const over = (top, under) => { const a = top[3]; return [0, 1, 2].map(i => top[i] * a + under[i] * (1 - a)).concat(1); };
  const lum = c => { const [r, g, b] = c.slice(0, 3).map(v => v / 255).map(v => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
  const ratio = (a, b) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05); };

  // Every colour that can be behind an element: one, or each stop of a gradient.
  const behind = el => {
    const layers = [];
    for (let e = el; e; e = e.parentElement) {
      const s = getComputedStyle(e), stops = s.backgroundImage.includes('gradient') ? s.backgroundImage.match(/rgba?\([^)]+\)/g).map(parse) : null;
      if (stops) { layers.push(stops); if (stops.every(c => c[3] === 1)) break; }
      const c = parse(s.backgroundColor);
      if (c[3] > 0) { layers.push([c]); if (c[3] === 1) break; }
    }
    return layers.reverse().reduce((under, layer) => under.flatMap(u => layer.map(c => over(c, u))), [[255, 255, 255, 1]]);
  };
  const seen = el => {
    if (modal && !modal.contains(el)) return false;
    if (!el.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true })) return false;
    for (let e = el; e; e = e.parentElement) { const s = getComputedStyle(e), r = e.getBoundingClientRect(); if ((s.position === 'absolute' && r.width <= 2 && r.height <= 2) || s.clipPath === 'inset(50%)' || s.clip === 'rect(1px, 1px, 1px, 1px)') return false; }
    const r = el.getBoundingClientRect();
    return r.width > 0 && r.height > 0;
  };
  const words = new Map();
  const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  while (walk.nextNode()) { const t = walk.currentNode, e = t.parentElement; if (t.data.trim() && !e.closest('script, style, noscript, option, .katex-mathml')) words.set(e, t.data.trim()); }
  for (const e of document.querySelectorAll('input:not([type=checkbox], [type=radio], [type=hidden]), select, textarea')) words.set(e, e.value || 'value');
  for (const [e, text] of words) {
    if (!seen(e) || e.matches(':disabled')) continue;
    const s = getComputedStyle(e), svg = e instanceof SVGElement, size = parseFloat(s.fontSize), need = size >= 24 || (size >= 18.66 && s.fontWeight >= 700) ? 3 : 4.5;
    const backs = svg ? [parse(getComputedStyle(e.parentElement.querySelector('rect')).fill)] : behind(e), ink = parse(svg ? s.fill : s.color);
    for (let p = e; p; p = p.parentElement) ink[3] *= parseFloat(getComputedStyle(p).opacity);
    const worst = Math.min(...backs.map(b => ratio(over(ink, b), b)));
    if (worst < need) problems.push(`contrast ${worst.toFixed(2)} (needs ${need}) on "${text.slice(0, 40)}" ${e.tagName}.${e.className.baseVal ?? e.className}`);
  }
  const wide = document.documentElement.scrollWidth - innerWidth;
  if (wide > 0) {
    const who = [...document.querySelectorAll('body *')].find(e => e.getBoundingClientRect().right > innerWidth + 1 && seen(e));
    problems.push(`scrolls sideways by ${wide}: ${who?.tagName}.${who?.className}`);
  }
  for (const img of document.images) if (seen(img) && img.complete && !img.naturalWidth) problems.push(`broken picture ${img.src}`);
  const ids = [...document.querySelectorAll('[id]')].map(e => e.id), twice = ids.filter((id, i) => ids.indexOf(id) !== i);
  if (twice.length) problems.push(`repeated ids ${[...new Set(twice)].slice(0, 5)}`);
  if (document.querySelectorAll('h1').length !== 1) problems.push(`${document.querySelectorAll('h1').length} main headings`);
  return problems;
}
