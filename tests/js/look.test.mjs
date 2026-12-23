import test from 'node:test'; import assert from 'node:assert/strict'; import { readFile, readdir, access } from 'node:fs/promises';
const root = new URL('../../', import.meta.url), read = p => readFile(new URL(p, root), 'utf8');
const list = async (dir, end) => (await readdir(new URL(dir, root))).filter(f => f.endsWith(end)).map(f => dir + f);
const tokens = await read('static/css/tokens.css'), bare = s => s.replace(/\/\*[\s\S]*?\*\//g, '');
const block = start => { const i = bare(tokens).indexOf(start); assert.ok(i >= 0, `no ${start}`); const s = bare(tokens).slice(i); return s.slice(s.indexOf('{') + 1, s.indexOf('}')); };
const vars = text => Object.fromEntries([...text.matchAll(/--([\w-]+):\s*([^;]+);/g)].map(m => [m[1], m[2].trim()]));
const light = vars(block('[data-theme="light"]')), dark = { ...light, ...vars(block('[data-theme="dark"]')) };
const lum = hex => { assert.match(hex, /^#[0-9a-f]{6}$/i); const [r, g, b] = [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16) / 255).map(c => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4)); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
export const ratio = (a, b) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05); };

const STATS = '{% if let Some(stats) = page.stats_origin %}<script async src="{{ stats }}/count.js" data-goatcounter="{{ stats }}/count"></script>{% endif %}';
const TEXT = [['ink', 'page'], ['ink', 'panel'], ['mute', 'page'], ['mute', 'panel'], ['link', 'page'], ['link', 'panel'], ['on-sun', 'sun'], ['on-sun', 'sun-hover'], ['on-solid', 'solid'], ['on-solid', 'solid-hover'], ['nav-ink', 'nav'], ['nav-ink', 'nav-on'],
  ['ink', 'pick'], ['ink', 'good-back'], ['ink', 'bad-back'], ['good', 'good-back'], ['bad', 'bad-back'], ['good', 'panel'], ['bad', 'panel'], ['good', 'page'], ['bad', 'page'], ['on-note', 'note'], ['ink', 'quiet'], ['ink', 'chip'],
  ['sea-ink', 'sea-top'], ['sea-tag-ink', 'sea-tag'], ['sea-tag-ink', 'sea-tag-dim'], ['sea-tag-ink', 'sea-tag-hot']];
const EDGES = [['edge', 'panel'], ['edge', 'page'], ['focus', 'page'], ['focus', 'panel'], ['nav-focus', 'nav'], ['nav-focus', 'nav-on'], ['sea-focus', 'sea-top'], ['sea-focus', 'sea-mid'], ['sea-focus', 'sea-low'], ['field-edge', 'panel'], ['field-edge', 'page'], ['strong-edge', 'panel']];
for (const [theme, t] of [['light', light], ['dark', dark]]) test(`${theme} text and edges are readable`, () => {
  for (const [pairs, min] of [[TEXT, 4.5], [EDGES, 3]]) for (const [a, b] of pairs) {
    const r = ratio(t[a], t[b]);
    if (process.env.SHOW) console.log(`${theme} ${a} on ${b}: ${r.toFixed(2)}`);
    assert.ok(r >= min, `${a} on ${b} is ${r.toFixed(2)}`);
  }
});
test('dark by choice and dark by device are the same', () => assert.deepEqual(vars(block('[data-theme="auto"]')), vars(block('[data-theme="dark"]'))));
test('named colours match the spec', () => assert.deepEqual(['abyss', 'deep', 'shallows', 'foam', 'sand', 'sun', 'palm', 'coral'].map(k => light[k].toUpperCase()), ['#06283D', '#0B5388', '#BDECEB', '#F1FAFA', '#F7E2AC', '#FFC93C', '#1D7A50', '#B23A22']));
test('styles use tokens, square corners and local files', async () => {
  for (const f of await list('static/css/', '.css')) {
    const css = bare(await read(f));
    assert.doesNotMatch(css, /border-radius:(?!\s*0\b)/, `${f} rounds a corner`);
    assert.doesNotMatch(css, /https?:|\/\/[a-z]/, `${f} loads from elsewhere`);
    if (!f.endsWith('tokens.css')) assert.doesNotMatch(css, /[\w-]+\s*:[^;{}]*(?:#[0-9a-f]{3,8}\b|rgba?\(|hsla?\()[^;{}]*;/i, `${f} has a colour outside tokens.css`);
    for (const [, v] of css.matchAll(/var\(--([\w-]+)/g)) assert.ok(v in light || css.includes(`--${v}:`) || bare(tokens).includes(`--${v}:`), `${f} uses unknown --${v}`);
    for (const [, u] of css.matchAll(/url\("?([^)"]+)"?\)/g)) await access(new URL(u.replace(/^\/static\//, 'static/'), u.startsWith('/') ? root : new URL(f, root)));
  }
});
test('templates carry nothing a self-only policy would block', async () => {
  for (const f of await list('templates/', '.html')) {
    const t = await read(f);
    assert.doesNotMatch(t, /<style|\sstyle=|\son\w+=|javascript:/i, f);
    // Allowed: our own files, data blocks (they never run), and the owner's page counter.
    for (const [tag] of t.replace(STATS, '').matchAll(/<script[^>]*>/g)) assert.match(tag, /src="\{\{ page\.asset\("js\/[\w-]+\.js"\) \}\}"|type="application\/json"/, f);
    assert.doesNotMatch(t, /(?:src|href)="(?:https?:)?\/\//, f);
  }
  const base = await read('templates/base.html');
  assert.ok(base.includes(STATS));
  for (const b of ['title', 'head', 'main', 'scripts']) assert.match(base, new RegExp(`{% block ${b} %}`));
});
test('scripts write no HTML strings or style attributes', async () => {
  for (const f of await list('static/js/', '.js')) assert.doesNotMatch(await read(f), /innerHTML|outerHTML|insertAdjacentHTML|renderToString|setAttribute\(\s*['"]style|\beval\(|new Function/, f);
});
test('empty days in the week have a readable outline', async () => assert.match(await read('static/css/base.css'), /\.week-days i \{[^}]*border: 2px solid var\(--edge\)/));
test('the Source Sans licence names its owner', async () => assert.match(await read('static/fonts/LICENSE-Source-Sans-3.txt'), /^Copyright [\d-]+ Adobe/));
test('font and maths licences ship with the files', () => Promise.all(['static/fonts/LICENSE-Jost.txt', 'static/fonts/LICENSE-Source-Sans-3.txt', 'static/katex/LICENSE'].map(p => access(new URL(p, root)))));
