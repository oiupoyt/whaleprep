// Says a TeX formula in plain words for screen readers. No page access.
// It covers the TeX that the question bank uses. A formula with anything else in it is given back as TeX.

const table = text => Object.fromEntries(text.trim().split('\n').map(l => { const [name, ...words] = l.trim().split(' '); return [name, words.join(' ')]; }));

const LOWER = 'alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu nu xi omicron pi rho sigma tau upsilon phi chi psi omega'.split(' ');
const WORDS = {
  ...Object.fromEntries(LOWER.flatMap(n => [[n, n], [`var${n}`, n], [n[0].toUpperCase() + n.slice(1), `capital ${n}`], [`var${n[0].toUpperCase()}${n.slice(1)}`, `capital ${n}`]])),
  ...table(`
    times times
    cdot dot
    bullet dot
    div divided by
    pm plus or minus
    mp minus or plus
    ast star
    star star
    le is less than or equal to
    leq is less than or equal to
    leqslant is less than or equal to
    ge is greater than or equal to
    geq is greater than or equal to
    geqslant is greater than or equal to
    lt is less than
    gt is greater than
    ll is much less than
    gg is much greater than
    ne is not equal to
    neq is not equal to
    approx is approximately
    simeq is approximately
    cong is congruent to
    sim is similar to
    equiv is equivalent to
    propto is proportional to
    infty infinity
    partial partial
    nabla del
    to to
    rightarrow to
    longrightarrow to
    leftarrow from
    longleftarrow from
    leftrightarrow to and from
    longleftrightarrow to and from
    mapsto maps to
    Rightarrow implies
    Longrightarrow implies
    implies implies
    Leftarrow is implied by
    Leftrightarrow if and only if
    Longleftrightarrow if and only if
    iff if and only if
    rightleftharpoons in equilibrium with
    leftrightharpoons in equilibrium with
    rightleftarrows in equilibrium with
    leftrightarrows in equilibrium with
    uparrow up arrow
    downarrow down arrow
    updownarrow up and down arrow
    nearrow up right arrow
    searrow down right arrow
    in in
    ni contains
    notin is not in
    cup union
    bigcup union
    cap intersection
    bigcap intersection
    subset is a subset of
    subseteq is a subset of or equal to
    supset contains
    supseteq contains or equals
    setminus without
    emptyset empty set
    varnothing empty set
    forall for all
    exists there exists
    wedge and
    land and
    vee or
    lor or
    neg not
    lnot not
    sim similar to
    oplus circled plus
    ominus circled minus
    otimes circled times
    odot circled dot
    angle angle
    measuredangle angle
    triangle triangle
    Delta capital delta
    square square
    Box square
    bigcirc circle
    parallel is parallel to
    perp is perpendicular to
    bot is perpendicular to
    degree degrees
    circ composed with
    prime prime
    therefore therefore
    because because
    ldots and so on
    cdots and so on
    dots and so on
    dotsc and so on
    dotsb and so on
    vdots and so on
    ddots and so on
    ell l
    hbar h bar
    Re real part
    Im imaginary part
    imath i
    jmath j
    AA angstrom
    surd root
    mid vertical bar
    vert vertical bar
    lvert vertical bar
    rvert vertical bar
    Vert double bar
    langle open angle bracket
    rangle close angle bracket
    lbrace open brace
    rbrace close brace
    lbrack open square bracket
    rbrack close square bracket
    lfloor floor of
    rfloor end floor
    lceil ceiling of
    rceil end ceiling
    backslash backslash
    log log
    ln natural log
    exp exp
    det determinant
    Pr P r
    sup supremum
    inf infimum
    bmod mod
    lll is much less than
    Downarrow down arrow
    Uparrow up arrow
    top transpose
    max maximum
    min minimum
    arg argument
    dim dimension
    gcd g c d
    deg degree
    sin sine
    cos cosine
    tan tangent
    cot cotangent
    sec secant
    csc cosecant
    cosec cosecant
    sinh hyperbolic sine
    cosh hyperbolic cosine
    tanh hyperbolic tangent
    arcsin inverse sine
    arccos inverse cosine
    arctan inverse tangent
    int integral
    iint double integral
    iiint triple integral
    oint closed integral
    sum sum
    prod product
    lim limit`),
};
const SIGNS = { '+': 'plus', '-': 'minus', '\u2212': 'minus', '\u2013': 'minus', '=': 'equals', '<': 'is less than', '>': 'is greater than', '*': 'star', '/': 'divided by', '|': 'vertical bar', '(': 'open bracket', ')': 'close bracket', '[': 'open square bracket', ']': 'close square bracket', '!': 'factorial', '\u00d7': 'times', '\u00b0': 'degrees', '\u2264': WORDS.le, '\u2265': WORDS.ge, '\u2192': 'to', '\u221e': 'infinity', '\u00b7': 'dot', '\u22c5': 'dot' };
const ESCAPED = { '%': 'percent', '{': 'open brace', '}': 'close brace', '|': 'double bar', '&': 'and', $: 'dollars', '#': 'number', _: '' };
const TRIG = new Set(['sin', 'cos', 'tan', 'cot', 'sec', 'csc', 'cosec', 'sinh', 'cosh', 'tanh']);
const BIG = new Set(['int', 'iint', 'iiint', 'oint', 'sum', 'prod', 'bigcup', 'bigcap']);
const set = text => new Set(text.split(' '));
const NOTHING = set('left right middle big Big bigg Bigg bigl bigr Bigl Bigr biggl biggr Biggl Biggr bigm limits nolimits displaystyle textstyle scriptstyle scriptscriptstyle hfill hline nonumber notag quad qquad thinspace enspace strut mathstrut relax allowbreak nobreak noindent bf it sf tt cal boldmath normalsize small large Large space');
const ROMAN = set('mathrm operatorname mathop mathrel mathbin mathord mathclose mathopen mathsf mathtt');
const TEXT = set('text textrm textbf textit texttt textsf textnormal mbox hbox');
const PLAIN = set('mathbf mathit mathbb mathcal mathscr mathfrak boldsymbol bm pmb underline underbrace overbrace boxed fbox cancel bcancel xcancel smash mathstrut ensuremath');
const BEFORE = { vec: 'vector', overrightarrow: 'vector', overleftarrow: 'reversed vector' };
const AFTER = { hat: 'hat', widehat: 'hat', bar: 'bar', overline: 'bar', dot: 'dot', ddot: 'double dot', tilde: 'tilde', widetilde: 'tilde', mathring: 'ring' };
const MATRICES = set('matrix pmatrix bmatrix Bmatrix vmatrix Vmatrix smallmatrix array cases');

class Unknown extends Error {}

const TOKEN = /\\(?:begin|end)\s*\{[^}]*\}|\\\\\*?(?:\s*\[\s*-?[\d.]+\s*[a-z]{2}\s*\])?|\\[a-zA-Z]+\*?|\\[\s\S]|\d+(?:[.,]\d+)*|\s+|[\s\S]/gu;

function reader(tex) {
  const tokens = tex.match(TOKEN) || [];
  let at = 0;
  const blank = t => t !== undefined && /^\s+$/.test(t);
  const skip = () => { while (blank(tokens[at])) at++; };
  const need = t => { skip(); if (tokens[at] !== t) throw new Unknown(); at++; };

  // One argument: a group, or the next single thing.
  function arg(mode) {
    skip();
    const t = tokens[at];
    if (t === undefined || t === '}' || t === '&') throw new Unknown();
    if (t === '{') { at++; const words = sequence(mode, '}'); need('}'); return words; }
    if (/^\d.+/.test(t)) { tokens[at] = t.slice(1); return t[0]; }
    return atom(mode);
  }
  const optional = mode => { skip(); if (tokens[at] !== '[') return ''; at++; const words = sequence(mode, ']'); need(']'); return words; };
  // Arguments that only affect looks are passed over unread.
  function pass() {
    skip();
    if (tokens[at] !== '{') { at++; return; }
    for (let depth = 0; at < tokens.length;) { const t = tokens[at++]; if (t === '{') depth++; if (t === '}' && !--depth) return; }
    throw new Unknown();
  }

  function table(kind, ends) {
    const rows = [[]];
    for (;;) {
      rows.at(-1).push(sequence('math', ends, true));
      const t = tokens[at];
      if (t === '&') at++;
      else if (t?.startsWith('\\\\') || t === '\\cr') { at++; rows.push([]); } else break;
    }
    const lines = rows.map(cells => cells.map(c => c.trim())).filter(cells => cells.some(Boolean));
    if (!MATRICES.has(kind)) return lines.map(cells => cells.filter(Boolean).join(' ')).join('; ');
    if (kind === 'cases') return `cases: ${lines.map(cells => cells.filter(Boolean).join(', ')).join('; ')}; end cases`;
    const name = /^[vV]matrix$/.test(kind) ? 'determinant' : 'matrix';
    return `${name}, ${lines.map((cells, i) => `row ${i + 1}: ${cells.map(c => c || 'blank').join(', ')}`).join('; ')}; end ${name}`;
  }

  function environment(t) {
    const name = t.match(/\{\s*([^}*]*)\*?\s*\}/)[1].trim(), end = tokens[at - 1].replace(/begin/, 'end').replace(/\s/g, '');
    if (/^(array|alignedat|subarray)$/.test(name)) { optional('text'); pass(); }
    const words = table(name, end);
    if (tokens[at]?.replace(/\s/g, '') !== end) throw new Unknown();
    at++;
    return words;
  }

  const compound = words => /\s/.test(words) && !/^(minus|capital|vector) \S+$/.test(words) && !/^\S+ (bar|hat)$/.test(words);
  const over = (a, b) => (compound(a) || compound(b) ? `fraction ${a} over ${b} end fraction` : `${a} over ${b}`);
  const root = (index, words) => `${{ '': 'square root', 2: 'square root', 3: 'cube root' }[index] || `root ${index}`} of ${words}${compound(words) ? ' end root' : ''}`;

  function atom(mode) {
    const t = tokens[at++];
    if (t === '{') { const words = sequence(mode, '}'); need('}'); return words; }
    if (t.startsWith('\\begin')) return environment(t);
    if (!t.startsWith('\\')) return mode === 'math' ? SIGNS[t] ?? (t === '~' ? '' : t) : mode === 'roman' && t !== '~' && t !== '/' ? SIGNS[t] ?? t : t === '~' ? ' ' : t === '/' ? ' per ' : t;
    if (!/^\\[a-zA-Z]/.test(t)) return t[1] in ESCAPED ? ESCAPED[t[1]] : '';
    const name = t.slice(1).replace(/\*$/, '');
    if (/^(left|right|middle|[bB]igg?[lrm]?)$/.test(name)) { skip(); if (tokens[at] === '.') at++; return ''; }
    if (/^[dtc]?frac$/.test(name)) return over(arg('math'), arg('math'));
    if (/^[dt]?binom$/.test(name)) return `${arg('math')} choose ${arg('math')}`;
    if (name === 'sqrt') { const index = optional('math'); return root(index, arg(mode)); }
    if (TEXT.has(name)) return ` ${arg('text')} `;
    if (ROMAN.has(name)) return arg('roman');
    if (PLAIN.has(name)) return arg(mode);
    if (name in BEFORE) return `${BEFORE[name]} ${arg('math')}`;
    if (name in AFTER) return `${arg(mode)} ${AFTER[name]}`;
    if (/^(overset|stackrel|underset)$/.test(name)) { const extra = arg('math'), base = arg('math'); return `${base} with ${extra} ${name === 'underset' ? 'below' : 'above'}`; }
    if (/^x(long)?(right|left|leftright|Right)(arrow|harpoons)$/.test(name) || name === 'xrightleftharpoons') {
      const below = optional('math'), above = arg('math'), base = name.includes('harpoons') ? WORDS.rightleftharpoons : name.startsWith('xleft') ? 'from' : 'to';
      const extra = [above && `${above} above`, below && `${below} below`].filter(Boolean).join(' and ');
      return extra ? `${base}, with ${extra},` : base;
    }
    if (name === 'buildrel') { const above = sequence('math', '\\over'); need('\\over'); const base = arg('math'); return above ? `${base} with ${above} above` : base; }
    if (name === 'eqalign' || name === 'matrix') { need('{'); const words = table(name, '}'); need('}'); return words; }
    if (name === 'pmod' || name === 'mod') return `mod ${arg('math')}`;
    if (name === 'substack') { need('{'); const words = table('', '}'); need('}'); return words; }
    if (name === 'not') return `not ${arg('math')}`;
    if (/^(color|phantom|hphantom|vphantom|hspace|vspace|label|tag|mspace)$/.test(name)) { pass(); return ''; }
    if (name === 'textcolor' || name === 'colorbox') { pass(); return arg(mode); }
    if (name === 'rule') { optional('text'); pass(); pass(); return ''; }
    if (/^(kern|mkern|mskip|hskip)$/.test(name)) { skip(); if (tokens[at] === '-') at++; if (/^[\d.]/.test(tokens[at] || '')) at++; skip(); if (tokens[at] === '.') at += 2; for (let i = 0; i < 2 && /^[a-z]$/.test(tokens[at] || ''); i++) at++; return ''; }
    if (NOTHING.has(name)) return '';
    if (name in WORDS) return WORDS[name];
    throw new Unknown();
  }

  function power(words) {
    if (words === '2') return 'squared';
    if (words === '3') return 'cubed';
    if (words === 'transpose') return words;
    if (words === WORDS.circ || words === 'degrees') return 'degrees';
    if (/^(prime ?)+$/.test(words)) return words;
    if (/^(\S+ )?(plus|minus)$/.test(words) || words === 'star') return `superscript ${words}`;
    return `to the power ${words}${compound(words) ? ' end power' : ''}`;
  }

  // An atom with whatever hangs above and below it.
  function scripted(mode) {
    const command = tokens[at].match(/^\\([a-zA-Z]+)/)?.[1];
    const bare = tokens[at] === '{' && tokens[at + 1] === '}' || tokens[at] === '^' || tokens[at] === '_';
    let base = tokens[at] === '^' || tokens[at] === '_' ? '' : atom(mode), sub = '', sup = '', primes = '';
    for (;;) {
      const from = at;
      skip();
      const t = tokens[at];
      if (t === '\\limits' || t === '\\nolimits') at++;
      else if (t === "'") { at++; primes += ' prime'; } else if (t === '^') { at++; sup += ` ${arg(mode === 'text' ? 'math' : mode)}`; } else if (t === '_') { at++; sub += ` ${arg(mode === 'text' ? 'math' : mode)}`; } else { at = from; break; }
    }
    [base, sub, sup] = [base, sub, sup].map((w, i) => (i ? tidy(w) : w));
    if (BIG.has(command)) return `${base}${sub && (sup ? ` from ${sub}` : ` over ${sub}`)}${sup && ` to ${sup}`} of`;
    if (command === 'lim') return `limit${sub && ` as ${sub.replace(/ to /, ' approaches ')}`} of`;
    if (command === 'log' && sub) return `log base ${sub}${sup && ` ${power(sup)}`}`;
    if (TRIG.has(command) && sup === 'minus 1') return `inverse ${base}`;
    if (sub) base += ` sub ${sub}${compound(sub) ? ' end sub' : ''}`;
    if (sup) base += ` ${bare ? `superscript ${sup}` : power(sup)}`;
    return base + primes;
  }

  // Everything up to `end`. In a table it also stops at the next cell or row.
  function sequence(mode, end, cells = false) {
    let out = [], top = null, joined = false;
    const add = (words, letter) => { if (letter && joined) out[out.length - 1] += words; else if (words) out.push(words); joined = letter; };
    for (;;) {
      const t = tokens[at];
      if (t === undefined || t.replace(/\s/g, '') === end) break;
      if (t === '}' || t.startsWith('\\end')) throw new Unknown();
      if (t === '\\rm') { at++; mode = 'roman'; joined = false; continue; } // the rest of this group is upright
      if (blank(t)) { at++; if (mode === 'text') add(' ', true); else joined = false; continue; }
      if (t === '&' || t.startsWith('\\\\') || t === '\\cr') { if (cells) break; at++; add(t === '&' ? '' : ';'); continue; }
      if (/^\\(over|atop|choose)$/.test(t)) { if (top) throw new Unknown(); at++; top = [t, tidy(out.join(' '))]; out = []; joined = false; continue; }
      // Letters of a word stay together in text and in upright type.
      const next = tokens.slice(at + 1).find(x => !blank(x)), hangs = next === '^' || next === '_' || next === "'";
      if (mode === 'text' ? !/^[\\{^_]/.test(t) : mode === 'roman' && /^\p{L}$/u.test(t)) { if (hangs && mode === 'roman') { const words = scripted(mode); add(words, true); joined = false; } else { at++; add(mode === 'text' && t === '~' ? ' ' : t, true); } continue; }
      add(scripted(mode), false);
    }
    const words = tidy(out.join(' '));
    if (!top) return words;
    const [kind, first] = top;
    return kind === '\\over' ? over(first, words) : kind === '\\choose' ? `${first} choose ${words}` : `${first} above ${words}`;
  }

  return () => { const words = sequence('math'); if (at < tokens.length) throw new Unknown(); return words; };
}

const tidy = words => words.replace(/\s+/g, ' ').replace(/ ([,;.:])/g, '$1').trim();

export function spoken(tex) {
  try { return reader(tex)(); } catch (e) { if (e instanceof Unknown) return tex; throw e; }
}
