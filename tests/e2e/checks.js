// Page checks for test_everything.py. Evaluated in the page; returns a list of problems.
() => {
  const problems = [], modal = document.querySelector('dialog[open]') || document.querySelector('[aria-modal="true"]');
  const parse = c => { const m = c.match(/[\d.]+/g)?.map(Number); return m ? [m[0], m[1], m[2], m[3] ?? 1] : [0, 0, 0, 0]; };
  const over = (top, under) => { const a = top[3]; return [0, 1, 2].map(i => top[i] * a + under[i] * (1 - a)).concat(1); };
  const lum = c => { const [r, g, b] = c.slice(0, 3).map(v => v / 255).map(v => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
  const ratio = (a, b) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05); };

  // The colours of a linear gradient behind a box, taken at its four corners.
  const gradient = (host, image, box) => {
    const [, inner] = image.match(/^linear-gradient\((.*)\)$/s) || [], area = host.getBoundingClientRect();
    if (!inner) throw new Error(`cannot read ${image}`);
    const parts = inner.split(/,(?![^(]*\))/).map(x => x.trim()), named = { 'to top': 0, 'to right': 90, 'to bottom': 180, 'to left': 270 };
    const turned = /deg|^to /.test(parts[0]) ? parts.shift() : 'to bottom', angle = (named[turned] ?? parseFloat(turned)) * Math.PI / 180;
    const dx = Math.sin(angle), dy = -Math.cos(angle), length = Math.abs(area.width * dx) + Math.abs(area.height * dy);
    const stops = parts.map((x, i) => { const at = x.replace(/rgba?\([^)]*\)/, '').trim(); return { c: parse(x.match(/rgba?\([^)]*\)/)[0]), t: at.endsWith('px') ? parseFloat(at) / length : at ? parseFloat(at) / 100 : i / (parts.length - 1) }; });
    const at = (x, y) => {
      const t = ((x - area.left - area.width / 2) * dx + (y - area.top - area.height / 2) * dy) / length + 0.5, i = stops.findIndex(s => s.t > t);
      if (i <= 0) return stops.at(i).c;
      const a = stops[i - 1], b = stops[i], f = (t - a.t) / (b.t - a.t);
      return a.c.map((v, k) => v + (b.c[k] - v) * f);
    };
    return [[box.left, box.top], [box.right, box.top], [box.left, box.bottom], [box.right, box.bottom]].map(p => at(...p));
  };
  const textBox = el => { const r = document.createRange(); r.selectNodeContents(el); const b = r.getBoundingClientRect(); return b.width ? b : el.getBoundingClientRect(); };

  // Every colour behind an element's text: one, or several where there is a gradient.
  const behind = el => {
    const layers = [];
    for (let e = el; e; e = e.parentElement) {
      const s = getComputedStyle(e), stops = s.backgroundImage.includes('gradient') ? gradient(e, s.backgroundImage, textBox(el)) : null;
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
  // The page itself, and the exam's question, which scrolls in a box of its own.
  for (const box of [document.documentElement, ...document.querySelectorAll('.exam-body')]) {
    const wide = box.scrollWidth - box.clientWidth, edge = box.getBoundingClientRect().left + box.clientWidth;
    if (wide <= 0) continue;
    // The first thing past the edge that no box in between scrolls or cuts off. Questions are drawn at random, so say which one it was.
    const held = e => { for (let p = e.parentElement; p && p !== box; p = p.parentElement) if (getComputedStyle(p).overflowX !== 'visible') return true; return false; };
    const who = [...box.querySelectorAll('*')].find(e => e.getBoundingClientRect().right > edge + 1 && seen(e) && !held(e));
    const question = who?.closest('.q')?.querySelector('.q-name')?.id.match(/\d+$/);
    problems.push(`scrolls sideways by ${wide}: ${who?.tagName}.${who?.className.baseVal ?? who?.className} "${who?.textContent.trim().slice(0, 40)}"${question ? ` in question ${question[0]}` : ''}`);
  }
  for (const img of document.images) if (seen(img) && img.complete && !img.naturalWidth) problems.push(`broken picture ${img.src}`);
  for (const h of document.querySelectorAll('h1, h2, h3, button, .tag')) if (seen(h) && h.scrollWidth > h.clientWidth + 1 && getComputedStyle(h).display !== 'inline') problems.push(`"${h.textContent.trim().slice(0, 40)}" is wider than its box`);
  // A control or text under something else cannot be pressed or read. Bars that stay put do not count: the page scrolls out from under them.
  const stays = e => { for (; e; e = e.parentElement) if (['fixed', 'sticky'].includes(getComputedStyle(e).position) && !e.contains(document.querySelector('.sea-scroll'))) return true; return false; };
  const cut = (e, x, y) => { for (let p = e.parentElement; p; p = p.parentElement) if (getComputedStyle(p).overflow !== 'visible') { const r = p.getBoundingClientRect(); if (x < r.left || x > r.right || y < r.top || y > r.bottom) return true; } return false; };
  const texts = [...words.keys()].filter(e => !(e instanceof SVGElement) && !e.closest('.katex'));
  for (const e of new Set([...document.querySelectorAll('button, a[href], input:not([type=hidden]), select, summary'), ...texts])) {
    if (!seen(e)) continue;
    const r = e.getBoundingClientRect();
    for (const x of [r.left + 4, r.left + r.width / 2, r.right - 4]) {
      const y = r.top + r.height / 2;
      if (x < 0 || x > innerWidth || y < 0 || y > innerHeight || cut(e, x, y)) continue;
      const top = document.elementFromPoint(x, y);
      if (top && !e.contains(top) && !top.contains(e) && !stays(top) && getComputedStyle(e).opacity !== '0') { problems.push(`"${(e.getAttribute('aria-label') || e.textContent).trim().slice(0, 40)}" is covered by ${top.tagName}.${top.className.baseVal ?? top.className}`); break; }
    }
  }
  const ids = [...document.querySelectorAll('[id]')].map(e => e.id), twice = ids.filter((id, i) => ids.indexOf(id) !== i);
  if (twice.length) problems.push(`repeated ids ${[...new Set(twice)].slice(0, 5)}`);
  if (document.querySelectorAll('h1').length !== 1) problems.push(`${document.querySelectorAll('h1').length} main headings`);
  return problems;
}
