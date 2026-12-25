// A practice session: one question at a time, marked at once.
import { make, readNumber, figureCredit, sourceLine, optionButtons, optionForKey, singleKeys, numberBox, rich, stemStart, drawMaths, showWhenDrawn, isHidden, whenIdle, loadForLater } from './question.js';
import { reveal } from './feedback.js';
import { postJson as post } from './post.js';

const $ = (sel, from = document) => from.querySelector(sel);
const readData = doc => JSON.parse($('#practice-data', doc).textContent);
// How long an answer may take before the student is told and can move on without waiting.
const PATIENCE = 2500;
const REASONS = [['concept', 'Did not know it'], ['calculation', 'Calculation slip'], ['misread', 'Misread it'], ['time', 'Ran out of time'], ['guess', 'Guessed']];

export function runPractice(data, sink) {
  const { questions } = data, answers = new Map(Object.entries(data.answers));
  const slot = $('[data-slot]'), nextButton = $('[data-do=next]');
  const signIn = `/sign-in?next=${encodeURIComponent(location.pathname)}`;
  const done = q => answers.has(String(q.id));

  let at = 0, card = null, shownAt = 0;
  const sending = new Map(); // question id to the answer on its way
  const slow = new Set(); // those that take too long to wait for
  const skipped = new Set();

  // ---- Answering ----

  function trouble(...content) {
    $('[data-trouble]', card)?.remove();
    if (!content.length) return;
    const box = make('p', { className: 'notice bad', role: 'alert', 'data-trouble': '' }, ...content);
    card.append(box);
    box.scrollIntoView({ block: 'nearest' }); // on a phone it would be below the screen
  }

  function answer(value) {
    const q = questions[at];
    if (sending.has(q.id) || done(q) || isHidden(slot)) return;
    const going = send(q, value).finally(() => { if (sending.get(q.id) === going) sending.delete(q.id); });
    sending.set(q.id, going);
    drawNext();
  }

  async function send(q, value) {
    const mine = card;
    trouble();
    for (const b of card.querySelectorAll('.opt')) b.setAttribute('aria-pressed', value.includes(b.dataset.value));
    const late = setTimeout(() => {
      slow.add(q.id);
      if (mine !== card) return;
      trouble('Your connection is slow. This answer is still being marked, and you can go on meanwhile.');
      $('[data-trouble]', card).classList.remove('bad'); // nothing is wrong yet
      drawNext();
    }, PATIENCE);
    let reply;
    try {
      reply = await sink.answer(q, value, Math.round(performance.now() - shownAt));
    } catch { reply = { status: 0 }; }
    clearTimeout(late);
    slow.delete(q.id);
    sending.delete(q.id);
    if (reply.status === 200 && reply.body) {
      answers.set(String(q.id), { value, ...reply.body });
      skipped.delete(q.id);
      if (reply.body.stage != null) data.stage = reply.body.stage;
      drawBar();
      if (mine === card) { trouble(); await feedback(q, true); }
      return;
    }
    if (mine !== card) return;
    drawNext();
    if (reply.status === 401) return trouble(make('b', {}, 'You have been signed out. '), make('a', { href: signIn }, 'Sign in again'), ' to carry on from this question.');
    const again = make('button', { type: 'button', className: 'btn' }, 'Try again');
    again.addEventListener('click', () => answer(value));
    trouble(reply.status === 0 ? 'Could not reach WhalePrep, so this is not marked yet. ' : `${(reply.body?.error || 'That did not work').replace(/\.$/, '')}. This is not marked yet. `, again);
  }

  // Three days is the last step before a mistake is cleared. A nearer date means it has a round left.
  const lastTime = a => a.right && /\b3 days/.test(a.back_on);
  function comesBack(a) {
    if (a.back_on) return !a.right ? `This one is back ${a.back_on}.` : lastTime(a) ? `One more time to be sure: it is back ${a.back_on}.` : `It is back ${a.back_on}.`;
    return a.right && data.unit_id == null ? 'Cleared from your mistakes.' : '';
  }

  function reasons(a) {
    const box = make('div', { className: 'reasons', role: 'group', 'aria-labelledby': 'why-wrong' }, make('p', { id: 'why-wrong' }, 'What went wrong?')), note = make('p', { role: 'status', className: 'reasons-note' });
    for (const [reason, words] of REASONS) {
      const b = make('button', { type: 'button', className: 'btn', 'aria-pressed': String(a.reason === reason) }, words);
      b.addEventListener('click', async () => {
        let ok = false;
        try { ok = (await sink.reason(a.try_id, reason)).status === 200; } catch { /* said below */ }
        note.textContent = ok ? '' : 'That did not save. Tap it again.';
        if (!ok) return;
        a.reason = reason;
        for (const other of box.querySelectorAll('button')) other.setAttribute('aria-pressed', other === b);
      });
      box.append(b);
    }
    box.append(note);
    return box;
  }

  async function feedback(q, fresh) {
    const a = answers.get(String(q.id)), back = comesBack(a), mine = card;
    $('[data-check]', card)?.remove();
    const input = $('.q-number input', card);
    if (input) { input.value = a.value; input.disabled = true; $('.q-number .btn', card).remove(); }
    drawNext();
    const extra = [];
    if (back) extra.push(make('p', {}, back));
    const drawn = reveal(card, a, ...extra);
    if (!a.right && a.try_id && sink.reason) card.append(reasons(a));
    if (!fresh) return;
    // The picked option is now disabled, so the keyboard would otherwise be left nowhere. Moving here also reads the
    // result out. It happens before the maths is drawn, which can take a moment.
    const box = $('[data-feedback]', card);
    box.setAttribute('role', 'group'); box.setAttribute('aria-label', `${$('b', box).textContent} ${back}`.trim()); box.tabIndex = -1;
    box.focus({ preventScroll: true });
    await drawn;
    if (mine === card) box.scrollIntoView({ block: 'nearest' });
  }

  // ---- Moving through ----

  function build(q, i) {
    const name = `name-${q.id}`;
    const c = make('article', { className: 'q', 'data-card': '' }, make('h1', { className: 'q-name', id: name, tabIndex: -1 }, `Question ${i + 1}, ${q.unit}`), ...sourceLine(q), rich(q.stem, 'q-stem'));
    if (q.kind === 'multi') {
      const check = make('button', { type: 'button', className: 'btn btn-solid', 'data-check': '' }, 'Check answer');
      check.addEventListener('click', () => {
        const value = picked();
        if (value) answer(value); else trouble('Pick at least one answer.');
      });
      // Each option turns on and off by itself until the answer is checked.
      const toggle = (_, b) => {
        if (sending.has(q.id) || done(q) || isHidden(slot)) return;
        b.setAttribute('aria-pressed', b.getAttribute('aria-pressed') !== 'true');
        trouble();
        drawNext();
      };
      const group = optionButtons(q.options, name, toggle);
      for (const b of group.querySelectorAll('.opt')) b.setAttribute('aria-pressed', 'false');
      c.append(make('p', { className: 'q-many' }, 'One or more answers are right.'), group, ...figureCredit(q), check, make('p', { className: 'q-keys' }, singleKeys() ? 'Keyboard: A to D picks answers, Enter checks them.' : 'Keyboard: Tab to an option and press Space.'));
      return c;
    }
    if (q.kind === 'mcq') { c.append(optionButtons(q.options, name, answer), ...figureCredit(q), make('p', { className: 'q-keys' }, singleKeys() ? 'Keyboard: A to D picks an answer, Enter moves on.' : 'Keyboard: Enter moves on once you have answered.')); return c; }
    const box = numberBox(q.id, () => { help.textContent = ''; help.classList.remove('wrong'); if (questions[at] === q) drawNext(); }), input = $('input', box), help = $('small', box);
    const check = make('button', { type: 'button', className: 'btn btn-solid', 'data-check': '' }, 'Check answer');
    const go = () => {
      const { value, problem } = readNumber(input.value);
      if (value) return answer(value);
      help.textContent = problem.includes('comma') ? problem : 'Enter a number, such as 12 or 3.5'; help.classList.add('wrong'); input.focus();
    };
    check.addEventListener('click', go);
    input.addEventListener('keydown', e => { if (e.key === 'Enter') { e.stopPropagation(); go(); } });
    c.append(box, check, ...figureCredit(q));
    return c;
  }

  const nextOpen = from => questions.findIndex((q, i) => i > from && !done(q) && !sending.has(q.id));
  const picked = () => [...card.querySelectorAll('.opt[aria-pressed=true]')].map(b => b.dataset.value).join('');
  // An answer that is there but not checked yet.
  const typed = () => Boolean($('.q-number input:enabled', card)?.value.trim()) || Boolean(questions[at].kind === 'multi' && !done(questions[at]) && picked());
  function drawNext() {
    const q = questions[at], answered = done(q) || slow.has(q.id), marking = sending.has(q.id) && !answered, last = nextOpen(at) < 0;
    nextButton.textContent = marking ? 'Marking' : last && answered ? 'Finish' : answered ? 'Next question' : typed() ? 'Check' : 'Skip';
    nextButton.classList.toggle('btn-solid', answered || (!marking && typed()));
    nextButton.setAttribute('aria-disabled', marking);
  }
  function drawBar() {
    $('[data-at]').textContent = `${at + 1} of ${questions.length}`;
    $('[data-bar]').max = questions.length;
    $('[data-bar]').value = questions.filter(done).length;
  }

  // The next question is drawn ahead, so that moving on is instant.
  const ahead = new Map();
  function ready(i) {
    if (!ahead.has(i)) { const c = build(questions[i], i); ahead.set(i, { c, drawn: drawMaths(c) }); }
    return ahead.get(i);
  }

  let settled = false;
  async function open(i, focus = true) {
    at = i;
    const { c, drawn } = ready(i);
    ahead.delete(i);
    card = c;
    slot.replaceChildren(card);
    drawBar(); drawNext();
    shownAt = performance.now();
    scrollTo(0, 0);
    if (focus) $('.q-name', card).focus();
    if (settled) await drawn;
    else { settled = true; await showWhenDrawn(slot, drawn); }
    if (card !== c) return;
    const following = nextOpen(i);
    whenIdle(() => { if (following > 0 && card === c) ready(following); else loadSea(); });
  }

  function next() {
    const q = questions[at];
    if (isHidden(slot) || (sending.has(q.id) && !slow.has(q.id))) return;
    // A typed number is an answer, not something to skip.
    if (!done(q) && !sending.has(q.id) && typed()) return $('[data-check]', card).click();
    if (!done(q)) skipped.add(q.id);
    const i = nextOpen(at);
    if (i < 0) finish(); else open(i);
  }

  // The score needs the answers that are still on their way. Each gives up by itself after a while.
  async function finish() {
    if (sending.size) {
      card = null;
      nextButton.setAttribute('aria-disabled', 'true');
      slot.replaceChildren(make('p', { className: 'notice', role: 'status' }, 'Marking your last answers.'));
      await Promise.allSettled([...sending.values()]);
    }
    summary();
  }

  // The chapter's island as it was before this session, and as it is now. Its drawing is only fetched for the end.
  let sea;
  const loadSea = () => (sea ??= import('./sea.js').catch(() => { sea = undefined; }));
  async function island() {
    const { unit_id: id, stage_before: before, stage: now } = data;
    if (id == null || before == null || now == null || !now) return null;
    const drawing = await loadSea();
    if (!drawing) return null; // no connection: the score matters more than the picture
    const { drawStage, growth, STAGES } = drawing;
    const one = (stage, when) => {
      const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
      drawStage(svg, stage, id);
      return make('div', { className: 'then' }, svg, make('figcaption', {}, make('span', {}, when), ' ', make('b', {}, STAGES[stage])));
    };
    const last = one(now, 'Now'), box = make('figure', { className: 'growth' });
    if (now > before) last.firstChild.classList.add('grew');
    if (now !== before) box.append(one(before, 'Before'));
    box.append(last);
    return make('section', { className: 'summary-island' }, box, make('p', {}, growth(questions[0].unit, before, now)));
  }

  const SHOWN = 8;
  function comingBack(got) {
    const groups = new Map();
    for (const [q, a] of got) if (a.back_on) {
      const key = `${a.right ? (lastTime(a) ? 'last' : 'again') : 'wrong'}|${a.back_on}`;
      groups.set(key, [...(groups.get(key) || []), q]);
    }
    return [...groups].map(([key, list]) => {
      const [kind, when] = key.split('|'), n = list.length;
      const rows = make('ul', { className: 'back', 'data-back': '' });
      for (const q of list.slice(0, SHOWN)) rows.append(make('li', { className: 'rich' }, stemStart(q.stem)));
      const words = `${kind === 'wrong' ? many(n, 'mistake is', 'mistakes are') : many(n, 'question is', 'questions are')} back ${when}${kind === 'last' ? ', one last time' : ''}.`;
      return make('section', { className: 'summary-back' }, make('h2', {}, words), rows, ...(n > SHOWN ? [make('p', { className: 'mute' }, `And ${n - SHOWN} more.`)] : []));
    });
  }

  const many = (n, one, more) => `${n} ${n === 1 ? one : more}`;
  async function summary() {
    card = null;
    const got = questions.filter(done).map(q => [q, answers.get(String(q.id))]), right = got.filter(([, a]) => a.right).length, left = questions.filter(q => !done(q));
    const main = make('div', { className: 'summary-main' }, make('h1', { tabIndex: -1 }, got.length ? `${right} of ${got.length} right` : 'Nothing answered yet'));
    const picture = await island(), back = comingBack(got);
    if (card) return; // moved on to a skipped question meanwhile
    if (picture) main.append(picture);
    if (got.length && right === got.length) main.append(make('p', {}, 'No new mistakes.'));
    const box = make('section', { className: 'summary', 'data-summary': '' }, main);
    if (back.length) box.append(make('div', { className: 'summary-side' }, ...back));
    const buttons = make('div', { className: 'btns' }, make('a', { className: 'btn btn-main', href: data.map_url || '/' }, 'Back to the map'));
    if (left.length) {
      const b = make('button', { type: 'button', className: 'btn' }, `Do the ${left.length} you skipped`);
      b.addEventListener('click', () => { $('.practice').classList.remove('over'); open(questions.indexOf(left[0])); });
      buttons.append(b);
    } else if (data.unit_id != null && data.again !== false) {
      buttons.append(data.again_url
        ? make('a', { className: 'btn', href: data.again_url }, ['advanced', 'neet'].includes(data.exam) ? 'Do more' : 'Do 10 more')
        : make('form', { method: 'post', action: '/practice' }, make('input', { type: 'hidden', name: 'unit', value: data.unit_id }), make('button', { className: 'btn' }, ['advanced', 'neet'].includes(data.exam) ? 'Do more' : 'Do 10 more')));
    }
    main.append(buttons);
    $('.practice').classList.add('over');
    slot.replaceChildren(box);
    $('h1', box).focus();
    drawMaths(box);
  }

  // ---- The optional clock counts up; nothing depends on it ----

  const CLOCK = 'wp-practice-clock', began = performance.now();
  let clockOn = false;
  try { clockOn = localStorage.getItem(CLOCK) === 'on'; } catch { /* off */ }
  function drawClock() {
    const box = $('[data-clock]'), s = Math.floor((performance.now() - began) / 1000);
    box.hidden = !clockOn;
    box.textContent = `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
    $('[data-do=clock]').textContent = clockOn ? 'Hide clock' : 'Show clock';
  }
  $('[data-do=clock]').addEventListener('click', () => {
    clockOn = !clockOn;
    try { localStorage.setItem(CLOCK, clockOn ? 'on' : 'off'); } catch { /* it still works for this visit */ }
    drawClock();
  });
  setInterval(() => { if (clockOn) drawClock(); }, 1000);

  nextButton.addEventListener('click', () => { if (card) next(); });
  document.addEventListener('keydown', e => {
    if (e.ctrlKey || e.altKey || e.metaKey || !card || isHidden(slot)) return;
    // Enter on a reason already given moves on, like Enter anywhere else.
    if (e.key === 'Enter' && e.target.matches('.reasons [aria-pressed=true]')) { e.preventDefault(); return next(); }
    if (e.target.matches('input, button, a, .figure, table')) return;
    const option = card.querySelectorAll('.opt')[optionForKey(e.key)];
    if (option) option.click();
    else if (e.key === 'Enter' && typed()) $('[data-check]', card)?.click();
    else if ((e.key === 'Enter' || e.key === 'ArrowRight') && done(questions[at])) next();
  });

  drawClock();
  const first = questions.findIndex(q => !done(q));
  if (first < 0) summary(); else open(first, false).then(() => whenIdle(loadForLater));
}

export function memberSink(data) {
  return {
    async answer(q, value, ms) {
      let reply = await post(`/api/practice/${data.id}/answer`, { qid: q.id, value, ms });
      // Already marked: an earlier reply was lost, or another tab answered. The page knows the result.
      if (reply.status === 409) {
        const page = readData(new DOMParser().parseFromString(await (await fetch(location.pathname, { cache: 'no-store', signal: AbortSignal.timeout?.(10_000) })).text(), 'text/html')), fresh = page.answers[q.id];
        if (fresh) reply = { status: 200, body: { ...fresh, stage: page.stage } };
      }
      return reply;
    },
    reason: (tryId, reason) => post(`/api/tries/${tryId}/reason`, { reason }),
  };
}

const node = document.querySelector('#practice-data');
if (node) {
  const data = JSON.parse(node.textContent);
  runPractice(data, memberSink(data));
}
