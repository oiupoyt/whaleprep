// The exam page. Answers live in exam-store.js, time in exam-clock.js; this file draws and listens.
import { createStore } from './exam-store.js';
import { createClock, show, notice } from './exam-clock.js';
import { renderMath } from './math.js';

const $ = (sel, from = document) => from.querySelector(sel);
const readData = doc => JSON.parse($('#exam-data', doc).textContent);
const data = readData(document), { questions } = data, api = `/api/attempts/${data.attempt}/`;
const body = $('.exam-body'), slot = $('[data-question]'), map = $('#exam-map'), submitBox = $('#submit-dialog'), overBox = $('#over-dialog');
const LETTERS = ['A', 'B', 'C', 'D'];

function make(tag, props = {}, ...children) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) if (k in e) e[k] = v; else e.setAttribute(k, v);
  e.append(...children);
  return e;
}

// ---- Clock and store ----

// The page is a little older than the moment the server wrote `now`.
const arrived = performance.getEntriesByType('navigation')[0]?.responseStart ?? performance.now();
const clock = createClock({ now: data.now + performance.now() - arrived, deadline: data.deadline_at });

async function send(items, { final = false } = {}) {
  const reply = await fetch(api + (final ? 'submit' : 'answers'), {
    method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ items }),
    credentials: 'same-origin', keepalive: true, signal: AbortSignal.timeout?.(10_000),
  });
  const answer = await reply.json().catch(() => null);
  clock.sync(answer?.now, answer?.deadline_at);
  return { status: reply.status, body: answer };
}

async function load() {
  const reply = await fetch(location.pathname, { credentials: 'same-origin', cache: 'no-store' });
  const fresh = readData(new DOMParser().parseFromString(await reply.text(), 'text/html'));
  clock.sync(fresh.now, fresh.deadline_at);
  return fresh.answers;
}

let storage;
try { storage = localStorage; } catch { /* blocked; the store reports it cannot keep answers */ }
const store = createStore({ attempt: data.attempt, answers: data.answers, send, load, storage, now: clock.now });

// ---- Leaving for the result ----

let left = false;
function leave({ url, late }) {
  if (left) return;
  left = true;
  if (late) try { sessionStorage.setItem('wp-exam-late', JSON.stringify({ attempt: data.attempt, late })); } catch { /* the result page just will not mention it */ }
  location.replace(/^\/(?![/\\])/.test(url || '') ? url : '/papers');
}

// ---- Status, messages and time ----

const signIn = `/sign-in?next=${encodeURIComponent(location.pathname)}`;
$('[data-sign-in]').href = signIn;
let touched = questions.some(q => store.get(q.id).seq > 0), lastStatus = '', shownStatus = '';

const say = text => { $('[data-say]').textContent = text; };
function alertBox(...content) { $('[data-alert]').replaceChildren(...(content.length ? [make('p', { className: 'notice bad' }, ...content)] : [])); }

function drawStatus() {
  const now = store.status(), box = $('[data-status]');
  const safe = store.kept();
  const text = { saved: touched ? 'Saved' : 'Answers save by themselves', saving: 'Saving', device: safe ? 'Kept on this device' : 'Not saved yet', 'signed-out': 'Sign in again', closed: 'Closed' }[now];
  if (text !== shownStatus) {
    shownStatus = text;
    box.replaceChildren(now === 'signed-out' ? make('a', { href: signIn }, text) : text);
    box.classList.toggle('trouble', now === 'device');
  }
  const problem = now + safe;
  if (problem === lastStatus) return;
  const before = lastStatus;
  lastStatus = problem;
  if (now === 'signed-out') alertBox(make('b', {}, 'You have been signed out. '), 'Your answers are on this device. ', make('a', { href: signIn }, 'Sign in again'), ' and they will send.');
  else if (now === 'device' && !safe) alertBox(make('b', {}, 'Your answers are not saved yet. '), 'This browser will not store them, so keep this page open until the connection is back.');
  else if (now === 'device') { alertBox(); say('No connection. Your answers are kept on this device and will send by themselves.'); } else if (now === 'saved') { if (/^(device|signed-out)/.test(before)) say('Connected again. Your answers are saved.'); alertBox(); }
}

let lastLeft = clock.left(), ending = false;
function tick() {
  if (left) return;
  const now = clock.left(), text = show(now), box = $('[data-clock]');
  if (box.textContent !== text) box.textContent = text;
  const words = notice(lastLeft, now);
  if (words) say(words);
  lastLeft = now;
  if (now <= 0 && !ending) timeUp();
}

const pause = ms => new Promise(r => setTimeout(r, ms));
async function timeUp() {
  ending = true;
  const words = $('[data-over]'), open = text => {
    words.textContent = text;
    submitBox.close();
    if (!overBox.open) { overBox.showModal(); $('#over-title').focus(); }
  };
  // The device clock and the page timer disagree, so ask the server before closing anything.
  while (clock.unsure() && !left) {
    await store.check();
    if (left || !clock.unsure()) break;
    $('#over-title').textContent = 'Checking the time';
    open('Your answers are on this device. This needs a connection.');
    await pause(3000);
  }
  if (left) return;
  if (clock.left() > 0) { overBox.close(); ending = false; return; }
  $('#over-title').textContent = 'Time is up';
  open('Sending your answers.');
  while (!left) {
    const r = await store.finish();
    if (r.ok) return leave(r);
    $('[data-over-sign-in]').hidden = r.status !== 'signed-out';
    open(r.status === 'signed-out' ? 'You have been signed out. Sign in again to see your result.' : 'Could not reach WhalePrep. Trying again. Answers that had already been saved will count.');
    await pause(3000);
  }
}
overBox.addEventListener('cancel', e => e.preventDefault());

// ---- Questions ----

const cards = new Map();
let at = Math.max(0, questions.findIndex(q => `#q${q.id}` === location.hash)), since = performance.now();

const isNumber = v => /^-?(\d+(\.\d+)?|\.\d+)$/.test(v);
// Phone keyboards differ: some type a comma for the point, or a long minus.
const tidy = v => v.trim().replace(',', '.').replace(/[\u2212\u2013]/g, '-').replace(/^\+/, '').replace(/\.$/, '').replace(/^(-?)\./, '$10.');
const answered = q => store.get(q.id).value !== '';
const nums = subject => questions.filter(q => q.kind === 'num' && q.subject === subject && answered(q)).length;
const full = q => q.kind === 'num' && data.num_max != null && !answered(q) && nums(q.subject) >= data.num_max;

function bankTime() {
  const q = questions[at], t = performance.now();
  store.set(q.id, { ms: Math.round(store.get(q.id).ms + t - since) });
  since = t;
}
function answer(value) {
  touched = true;
  bankTime();
  store.set(questions[at].id, { value });
}

// Bank HTML is cleaned by the server. Parsing it apart from the page means nothing loads before we listen for failures.
function rich(html, className, card, name) {
  const e = make('div', { className: `rich ${className}` });
  e.append(...new DOMParser().parseFromString(html, 'text/html').body.childNodes);
  for (const img of e.querySelectorAll('img')) {
    if (!img.alt) img.alt = `Figure for ${name}`;
    img.addEventListener('error', () => {
      if (img.hidden) return;
      img.hidden = true;
      img.after(make('span', { className: 'figure-gone' }, 'Figure did not load'));
      $('[data-figures]', card).hidden = false;
    });
  }
  return e;
}

function retryFigures(card) {
  $('[data-figures]', card).hidden = true;
  for (const gone of card.querySelectorAll('.figure-gone')) {
    const img = gone.previousElementSibling, url = new URL(img.src);
    url.searchParams.set('again', Date.now());
    gone.remove(); img.hidden = false; img.src = url.href;
  }
}

function build(q, i) {
  const card = make('article', { className: 'q' }), name = `question ${i + 1}`;
  const head = make('h1', { className: 'q-name', id: `name-${q.id}`, tabIndex: -1 }, `Question ${i + 1}, ${q.subject}`);
  if (!q.scored) head.append(make('span', { className: 'tag' }, 'Not marked'));
  const again = make('button', { type: 'button', className: 'btn' }, 'Try again');
  again.addEventListener('click', () => retryFigures(card));
  const figures = make('p', { className: 'notice bad', hidden: true, 'data-figures': '' }, make('b', {}, 'Figure did not load. '), 'Check your connection. ', again);
  card.append(head, figures);
  card.append(rich(q.stem, 'q-stem', card, name));
  if (!q.scored) card.append(make('p', { className: 'mute' }, 'The answer to this question could not be checked, so it does not count towards your score.'));
  if (q.kind === 'mcq') {
    const group = make('div', { className: 'opts', role: 'group', 'aria-labelledby': `name-${q.id}` });
    q.options.forEach((html, n) => {
      const text = make('span'), b = make('button', { type: 'button', className: 'opt', 'data-value': LETTERS[n] }, make('i', {}, String(n + 1)), text);
      text.append(rich(html, '', card, `answer ${n + 1}`));
      b.addEventListener('click', () => answer(LETTERS[n]));
      group.append(b);
    });
    card.append(group, make('p', { className: 'q-keys' }, 'Keyboard: 1 to 4 picks an answer, arrow keys move.'));
  } else {
    const input = make('input', { type: 'text', id: `num-${q.id}`, inputMode: 'decimal', autocomplete: 'off', maxLength: 20, 'aria-describedby': `help-${q.id}`, enterKeyHint: 'done' });
    const sign = make('button', { type: 'button', className: 'btn', 'aria-label': 'Change sign' }, '+/\u2212');
    const change = () => { const v = tidy(input.value); answer(isNumber(v) ? v : ''); drawAnswer(); };
    input.addEventListener('input', change);
    input.addEventListener('keydown', e => { if (e.key === 'Enter') input.blur(); });
    sign.addEventListener('click', () => {
      if (input.readOnly) return;
      const v = input.value.trim().replace(/^[\u2212\u2013]/, '-');
      input.value = v.startsWith('-') ? v.slice(1) : `-${v}`; change(); input.focus();
    });
    card.append(make('div', { className: 'q-number' }, make('label', { htmlFor: input.id }, 'Your answer'), input, sign, make('small', { id: `help-${q.id}`, role: 'status' })));
    card.append(make('p', { className: 'q-keys' }, 'Keyboard: type the number, then press Enter. Arrow keys move.'));
  }
  return card;
}

// Shows what the store holds, in the open question and the buttons.
function drawAnswer() {
  const q = questions[at], card = cards.get(q.id), a = store.get(q.id);
  for (const b of card.querySelectorAll('.opt')) b.setAttribute('aria-pressed', b.dataset.value === a.value);
  const input = $('.q-number input', card);
  if (input) {
    const help = $('.q-number small', card), blocked = full(q), typed = tidy(input.value);
    if (typed !== a.value && (document.activeElement !== input || a.value)) input.value = a.value;
    input.readOnly = blocked;
    const unfinished = input.value !== '' && !a.value;
    help.classList.toggle('wrong', unfinished || blocked);
    const text = blocked ? `You have answered ${data.num_max} of these in ${q.subject}. Clear one first.` : unfinished ? 'Not a number yet, so it is not saved.' : 'A number, such as 12 or 3.5';
    if (help.textContent !== text) help.textContent = text;
  }
  $('[data-do=mark]').setAttribute('aria-pressed', a.marked);
  $('[data-do=clear]').setAttribute('aria-disabled', !a.value && !input?.value);
  $('[data-do=back]').setAttribute('aria-disabled', at === 0);
  $('[data-do=next]').textContent = at === questions.length - 1 ? 'Review and submit' : 'Save and next';
}

let settled = false;
async function open(i, focus = false) {
  if (i < 0 || i >= questions.length) return;
  bankTime();
  at = i;
  const q = questions[i];
  if (!cards.has(q.id)) cards.set(q.id, build(q, i));
  const card = cards.get(q.id);
  // The first question waits a moment for the maths files, so raw TeX does not flash.
  if (!settled) { body.classList.add('settling'); setTimeout(settle, 1500); }
  slot.replaceChildren(card);
  history.replaceState(null, '', `#q${q.id}`);
  $('[data-at]').textContent = `Question ${i + 1} of ${questions.length}`;
  drawAnswer(); drawMap();
  body.scrollTop = 0; scrollTo(0, 0);
  if (focus) $('.q-name', card).focus(); else if (settled) say(`Question ${i + 1}, ${q.subject}`);
  if (!card.dataset.maths) {
    card.dataset.maths = '1';
    if (!await renderMath(card)) { card.dataset.maths = ''; mathsFailed(card); }
  }
  settle();
}
function settle() { settled = true; body.classList.remove('settling'); }
function mathsFailed(card) {
  if ($('[data-maths-help]', card)) return;
  const again = make('button', { type: 'button', className: 'btn' }, 'Try again');
  const box = make('p', { className: 'notice bad', 'data-maths-help': '' }, make('b', {}, 'Maths did not load, so it shows as code. '), again);
  again.addEventListener('click', async () => { if (await renderMath(card)) { box.remove(); card.dataset.maths = '1'; } });
  $('.q-name', card).after(box);
}

// ---- Question map ----

const cells = new Map();
for (const subject of new Set(questions.map(q => q.subject))) {
  const list = make('ol', { className: 'pal' }), id = `group-${cells.size}`;
  list.setAttribute('aria-labelledby', id);
  questions.forEach((q, i) => {
    if (q.subject !== subject) return;
    const b = make('button', { type: 'button' }, String(i + 1));
    b.addEventListener('click', () => { closeMap(false); open(i, true); });
    cells.set(i, b);
    list.append(make('li', {}, b));
  });
  $('[data-groups]').append(make('h3', { id }, subject), list);
}
function drawMap() {
  questions.forEach((q, i) => {
    const a = store.get(q.id), b = cells.get(i), state = [a.marked && 'marked', a.value && 'answered'].filter(Boolean);
    b.className = state.join(' ');
    b.dataset.state = state.join('-') || 'blank';
    b.setAttribute('aria-label', `Question ${i + 1}, ${[a.value ? 'answered' : 'not answered', a.marked && 'marked'].filter(Boolean).join(', ')}`);
    if (i === at) b.setAttribute('aria-current', 'true'); else b.removeAttribute('aria-current');
  });
  const box = $('[data-groups]'), cell = cells.get(at).getBoundingClientRect(), view = box.getBoundingClientRect();
  if (cell.height && (cell.top < view.top || cell.bottom > view.bottom)) box.scrollTop += cell.top - view.top - view.height / 2;
}

// On a phone the map covers the page, so everything behind it is out of reach until it closes.
const behind = [...$('#exam').children].filter(e => e !== map && !e.matches('[data-say]'));
function openMap() {
  map.classList.add('open'); map.setAttribute('role', 'dialog'); map.setAttribute('aria-modal', 'true');
  behind.forEach(e => { e.inert = true; });
  drawMap(); map.focus();
}
function closeMap(refocus = true) {
  if (!map.classList.contains('open')) return;
  map.classList.remove('open'); map.removeAttribute('role'); map.removeAttribute('aria-modal');
  behind.forEach(e => { e.inert = false; });
  if (refocus) $('[data-do=map]').focus();
}
matchMedia('(min-width: 900px)').addEventListener('change', () => closeMap(false));

// ---- Submitting ----

function review() {
  const box = $('[data-review]'), part = (title, list) => {
    const ol = make('ol', { className: 'pal' });
    for (const i of list) {
      const b = make('button', { type: 'button', 'aria-label': `Go to question ${i + 1}` }, String(i + 1));
      b.addEventListener('click', () => { submitBox.close(); open(i, true); });
      ol.append(make('li', {}, b));
    }
    return [make('h3', {}, title), ol];
  };
  const all = questions.map((q, i) => i), blank = all.filter(i => !answered(questions[i])), marked = all.filter(i => store.get(questions[i].id).marked);
  box.replaceChildren(
    ...(blank.length ? part(`${blank.length} not answered`, blank) : [make('p', {}, 'Every question is answered.')]),
    ...(marked.length ? part(`${marked.length} marked for review`, marked) : []));
}
function askToSubmit() {
  closeMap(false); review();
  $('[data-submit-error]').hidden = true;
  submitBox.showModal();
}
async function sendPaper(button) {
  if (button.getAttribute('aria-disabled') === 'true') return;
  const error = $('[data-submit-error]');
  error.hidden = true;
  button.setAttribute('aria-disabled', 'true'); button.textContent = 'Sending your answers';
  const r = await store.finish();
  if (r.ok) return leave(r);
  button.removeAttribute('aria-disabled'); button.textContent = 'Submit paper';
  error.replaceChildren(...(r.status === 'signed-out'
    ? ['You have been signed out. Your answers are on this device. ', make('a', { href: signIn }, 'Sign in again'), ' to submit.']
    : [r.error || 'Could not reach WhalePrep. Your answers are kept here. Check your connection and try again.']));
  error.hidden = false;
}

// ---- Listening ----

const actions = {
  mark() { touched = true; const q = questions[at]; bankTime(); store.set(q.id, { marked: !store.get(q.id).marked }); },
  clear() { const input = $('.q-number input', slot); if (input) input.value = ''; answer(''); drawAnswer(); },
  back() { open(at - 1); },
  next() { if (at === questions.length - 1) askToSubmit(); else open(at + 1); },
  map: openMap, 'close-map': closeMap, submit: askToSubmit,
  stay() { submitBox.close(); }, send: sendPaper,
};
document.addEventListener('click', e => {
  const b = e.target.closest('[data-do]');
  if (b && (b.dataset.do === 'send' || b.getAttribute('aria-disabled') !== 'true')) actions[b.dataset.do](b);
});
document.addEventListener('keydown', e => {
  if (e.ctrlKey || e.altKey || e.metaKey || document.querySelector('dialog[open]')) return;
  if (map.classList.contains('open')) { if (e.key === 'Escape') closeMap(); return; }
  if (e.target.matches('input, textarea, select')) return;
  if (e.key === 'ArrowRight') return void open(at + 1);
  if (e.key === 'ArrowLeft') return void open(at - 1);
  const input = $('.q-number input', slot);
  if (input) { if (/^[-.\d]$/.test(e.key)) input.focus(); return; }
  if (/^[1-4]$/.test(e.key)) slot.querySelectorAll('.opt')[e.key - 1]?.click();
});

store.subscribe(({ changed, refused } = {}) => {
  if (store.status() === 'closed') return leave(store.result());
  if (changed) { drawAnswer(); drawMap(); }
  drawStatus();
  if (refused) alertBox(make('b', {}, `Question ${questions.findIndex(q => String(q.id) === refused.qid) + 1} was not saved. `), refused.error);
});
addEventListener('storage', e => store.sync(e.key, e.newValue));
addEventListener('online', () => store.check());
addEventListener('pageshow', e => { if (e.persisted) { left = false; store.check(); } });
addEventListener('pagehide', () => store.flush());
addEventListener('beforeunload', e => { if (!left && !store.kept() && store.status() !== 'saved') e.preventDefault(); });
document.addEventListener('visibilitychange', async () => {
  if (document.hidden) { bankTime(); store.flush(); return; }
  since = performance.now();
  await store.check();
  tick();
});
setInterval(tick, 250);
setInterval(() => { if (!document.hidden) store.check(); }, 60_000);

drawStatus();
tick();
await open(at);

// Fetch the figures one by one, so the paper still works if the connection drops later.
const figures = [];
for (const q of questions) for (const [, src] of [q.stem, ...(q.options || [])].join(' ').matchAll(/<img[^>]*\ssrc="([^"]+)"/g)) {
  const img = new Image();
  figures.push(img);
  img.src = src.replaceAll('&amp;', '&');
  await img.decode().catch(() => {});
}
