// The exam page. Answers live in exam-store.js, time in exam-clock.js; this file draws and listens.
import { createStore } from './exam-store.js';
import { createClock, show, notice } from './exam-clock.js';
import { postJson } from './post.js';
import { make, readNumber, rich, figureCredit, optionButtons, optionForKey, singleKeys, numberBox, drawMaths, showWhenDrawn, isHidden, whenIdle, loadForLater } from './question.js';

const $ = (sel, from = document) => from.querySelector(sel);
const readData = doc => JSON.parse($('#exam-data', doc).textContent);
const data = readData(document), { questions } = data, api = `/api/attempts/${data.attempt}/`;
const body = $('.exam-body'), slot = $('[data-question]'), map = $('#exam-map'), submitBox = $('#submit-dialog'), overBox = $('#over-dialog');

// ---- Clock and store ----

// The page is a little older than the moment the server wrote `now`.
const arrived = performance.getEntriesByType('navigation')[0]?.responseStart ?? performance.now();
const clock = createClock({ now: data.now + performance.now() - arrived, deadline: data.deadline_at });

async function send(items, { final = false } = {}) {
  const reply = await postJson(api + (final ? 'submit' : 'answers'), { items }, { wait: 10_000, keepalive: true });
  clock.sync(reply.body?.now, reply.body?.deadline_at);
  return reply;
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
  const problem = now + safe + store.wrongAccount();
  if (problem === lastStatus) return;
  const before = lastStatus;
  lastStatus = problem;
  if (now === 'signed-out' && store.wrongAccount()) alertBox(make('b', {}, 'This paper belongs to another account. '), 'Your answers are on this device. ', make('a', { href: signIn }, 'Sign in'), ' with the account you started it with and they will send.');
  else if (now === 'signed-out') alertBox(make('b', {}, 'You have been signed out. '), 'Your answers are on this device. ', make('a', { href: signIn }, 'Sign in again'), ' and they will send.');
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

const answered = q => store.get(q.id).value !== '';
// Numericals that cannot earn marks do not count towards the limit, here or on the server.
const nums = subject => questions.filter(q => q.kind === 'num' && q.scored && q.subject === subject && answered(q)).length;
const full = q => q.kind === 'num' && q.scored && data.num_max != null && !answered(q) && nums(q.subject) >= data.num_max;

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

function build(q, i) {
  const card = make('article', { className: 'q', 'data-card': '' }), name = `name-${q.id}`;
  const head = make('h1', { className: 'q-name', id: name, tabIndex: -1 }, `Question ${i + 1}, ${q.subject}`);
  card.append(head, rich(q.stem, 'q-stem'));
  if (!q.scored) {
    head.append(make('span', { className: 'tag' }, 'Not marked'));
    card.append(make('p', { className: 'mute' }, 'The answer to this question could not be checked, so it does not count towards your score.'));
  }
  const number = q.kind === 'num';
  if (number) {
    const box = numberBox(q.id, v => { answer(v); drawAnswer(); }), input = $('input', box);
    input.addEventListener('keydown', e => { if (e.key === 'Enter') input.blur(); });
    card.append(box);
  } else card.append(optionButtons(q.options, name, answer));
  card.append(
    ...figureCredit(q),
    make('button', { type: 'button', className: 'btn q-clear', 'data-do': 'clear' }, 'Clear answer'),
    make('p', { className: 'q-keys' }, number ? 'Keyboard: type the number, then press Enter. Arrow keys move.' : singleKeys() ? 'Keyboard: A to D picks an answer, arrow keys move.' : 'Keyboard: arrow keys move.'));
  return card;
}

// Shows what the store holds, in the open question and the buttons.
function drawAnswer() {
  const q = questions[at], card = cards.get(q.id), a = store.get(q.id);
  for (const b of card.querySelectorAll('.opt')) b.setAttribute('aria-pressed', b.dataset.value === a.value);
  const input = $('.q-number input', card);
  if (input) {
    const help = $('.q-number small', card), blocked = full(q), typed = readNumber(input.value);
    // Text that is not a number yet stays as typed, next to the reason it is not saved.
    if (typed.value !== a.value) input.value = a.value;
    input.readOnly = blocked;
    const problem = a.value ? '' : readNumber(input.value).problem;
    help.classList.toggle('wrong', Boolean(problem) || blocked);
    const text = blocked ? `You have answered ${data.num_max} of these in ${q.subject}. Clear one first.` : problem || 'A number, such as 12 or 3.5';
    if (help.textContent !== text) help.textContent = text;
  }
  $('[data-do=mark]').setAttribute('aria-pressed', a.marked);
  document.querySelectorAll('[data-do=clear]').forEach(b => b.setAttribute('aria-disabled', !a.value && !input?.value));
  $('[data-do=back]').setAttribute('aria-disabled', at === 0);
  $('[data-do=next]').textContent = at === questions.length - 1 ? 'Review and submit' : 'Save and next';
}

// Drawn once. The next question is drawn ahead, so that moving on is instant.
function ready(i) {
  const q = questions[i];
  if (!cards.has(q.id)) cards.set(q.id, build(q, i));
  const card = cards.get(q.id);
  card.drawn ??= drawMaths(card);
  return card;
}

let settled = false;
async function open(i, focus = false) {
  if (i < 0 || i >= questions.length) return;
  bankTime();
  at = i;
  const q = questions[i];
  const card = ready(i);
  slot.replaceChildren(card);
  history.replaceState(null, '', `#q${q.id}`);
  $('[data-at]').textContent = `Question ${i + 1} of ${questions.length}`;
  drawAnswer(); drawMap();
  body.scrollTop = 0; scrollTo(0, 0);
  if (focus) $('.q-name', card).focus(); else if (settled) say(`Question ${i + 1}, ${q.subject}`);
  if (settled) await card.drawn;
  else { settled = true; await showWhenDrawn(body, card.drawn); }
  if (at === i && i + 1 < questions.length) whenIdle(() => ready(i + 1));
}

// ---- Question map ----

const cells = new Map(), wide = matchMedia('(min-width: 900px)');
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
  if (!wide.matches && !map.classList.contains('open')) return; // not on the screen, and measuring it takes time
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
wide.addEventListener('change', () => { closeMap(false); drawMap(); });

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
  if (b && isHidden(body) && ['mark', 'clear', 'back', 'next'].includes(b.dataset.do)) return;
  if (b && (b.dataset.do === 'send' || b.getAttribute('aria-disabled') !== 'true')) actions[b.dataset.do](b);
});
document.addEventListener('keydown', e => {
  if (e.ctrlKey || e.altKey || e.metaKey || isHidden(body) || document.querySelector('dialog[open]')) return;
  if (map.classList.contains('open')) { if (e.key === 'Escape') closeMap(); return; }
  if (e.target.matches('input, textarea, select, .figure, table')) return; // arrow keys slide a wide figure or table
  if (e.key === 'ArrowRight') return void open(at + 1);
  if (e.key === 'ArrowLeft') return void open(at - 1);
  const input = $('.q-number input', slot);
  if (input) { if (singleKeys() && /^[-.\d]$/.test(e.key)) input.focus(); return; }
  const option = slot.querySelectorAll('.opt')[optionForKey(e.key)];
  if (option) { option.click(); say(`Option ${option.dataset.value} picked`); }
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

// The figures of later questions come one at a time once the page is quiet, so the paper still works if the connection
// drops. The open question and the next one have loaded theirs already.
const figures = [];
whenIdle(async () => {
  await loadForLater();
  for (const q of questions) for (const [, src] of [q.stem, ...(q.options || [])].join(' ').matchAll(/<img[^>]*\ssrc="([^"]+)"/g)) {
    const img = new Image();
    img.fetchPriority = 'low';
    figures.push(img);
    img.src = src.replaceAll('&amp;', '&');
    await img.decode().catch(() => {});
  }
});
