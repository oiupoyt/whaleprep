// A guest session: questions come from the server, progress stays on this device.
import { runPractice } from './practice.js';
import { make } from './question.js';
import { postJson as post } from './post.js';
import { createStore, keyFor, choose, dueIds, pending, resume, islands, current, inDays, istDay } from './guest-store.js';

const $ = sel => document.querySelector(sel);
const data = JSON.parse($('#guest-data').textContent), units = data.units;
const main = data.exam === 'main', chapters = `/guest/practice${main ? '' : `?exam=${data.exam}`}`;
const store = (() => { try { return createStore(globalThis.localStorage, keyFor(data.exam)); } catch { return createStore(null); } })();
const slot = $('[data-slot]'), bar = $('[data-bar]'), foot = $('.practice-foot');

function drawNotice() {
  const box = $('[data-store-notice]'), words = store.notice();
  box.textContent = words;
  box.hidden = !words;
}

function problem(title, words, ...links) {
  bar.hidden = true;
  foot.hidden = true;
  const box = make('section', { className: 'panel' }, make('h1', { tabIndex: -1 }, title), make('p', {}, words));
  const row = make('div', { className: 'btns' });
  for (const [href, text, kind] of links) row.append(make('a', { className: kind || 'btn', href }, text));
  box.append(row);
  slot.replaceChildren(box);
  $('h1', box).focus();
}

async function mark(session, qid, value) {
  const reply = await post('/api/guest/mark', { qid, value });
  if (reply.status === 200 && reply.body) store.mark(session, qid, reply.body, Date.now());
  drawNotice();
  return reply;
}

async function flush() {
  for (const { session, qid, value } of pending(store.read())) {
    try { await mark(session, qid, value); } catch { /* it stays pending */ }
  }
}

function saveBaseline(state) {
  try {
    const table = islands(units, state.tries);
    sessionStorage.setItem(`wp-guest-sea${main ? '' : `-${data.exam}`}`, JSON.stringify({ current: current(units, state.tries), stages: Object.fromEntries(table.map(o => [o.unit_id, o.stage])) }));
  } catch { /* the map just will not animate */ }
}

const GONE = 'Your progress was deleted in another tab.';

function sinkFor(session) {
  return {
    async answer(q, value) {
      if (!store.read().open?.[session.id]) return { status: 409, body: { error: GONE } };
      store.answer(session.id, q.id, value);
      drawNotice();
      const reply = await post('/api/guest/mark', { qid: q.id, value });
      if (reply.status !== 200 || !reply.body) return reply;
      const now = Date.now();
      store.mark(session.id, q.id, reply.body, now);
      drawNotice();
      const state = store.read(), mine = state.open?.[session.id], entry = mine?.answers?.[String(q.id)];
      if (!mine || !entry || entry.pending === true) return { status: 409, body: { error: GONE } };
      const row = state.retries[String(q.id)];
      const body = { ...reply.body, back_on: row ? inDays(row[1] - istDay(now)) : null };
      if (session.unit_id != null) body.stage = islands(units, state.tries).find(o => o.unit_id === session.unit_id)?.stage ?? 0;
      return { status: 200, body };
    },
  };
}

async function start() {
  drawNotice();
  slot.replaceChildren(make('p', { className: 'notice' }, 'Getting your questions.'));
  await flush();
  let state = store.read();
  const retry = data.retry, wanted = data.unit;
  let session = resume(state, retry ? null : wanted);
  if (!session) {
    let ids;
    if (retry) ids = dueIds(state.retries, Date.now(), 10);
    else {
      let found;
      try { found = await fetch(`/api/guest/units/${wanted}`, { cache: 'no-store' }); } catch { found = null; }
      if (!found?.ok) return problem('Could not load this chapter.', 'Check your connection and try again.', ['', 'Try again'], [chapters, 'Pick a chapter']);
      ids = choose(await found.json(), state.tries, 10);
    }
    if (!ids.length) {
      if (retry) return problem('Nothing to retry today.', 'Questions you get wrong come back here the next day.', [chapters, 'Pick a chapter', 'btn btn-main'], [data.map_url, 'Back to the map']);
      return problem('No questions here yet.', 'Try another chapter.', [chapters, 'Pick a chapter', 'btn btn-main']);
    }
    saveBaseline(state);
    const now = Date.now(), id = `${now}-${Math.random().toString(36).slice(2, 8)}`;
    store.begin(retry ? null : wanted, ids, now, id);
    drawNotice();
    session = store.state().open[id];
  }
  let reply;
  try { reply = await fetch(`/api/guest/questions?ids=${session.qids.join(',')}`, { cache: 'no-store' }); } catch { reply = null; }
  if (!reply?.ok) return problem('Could not load these questions.', 'Check your connection and try again.', ['', 'Try again'], [chapters, 'Pick a chapter']);
  const questions = await reply.json();
  if (retry) {
    const got = new Set(questions.map(q => String(q.id)));
    const missing = session.qids.filter(id => !got.has(String(id)));
    if (missing.length) {
      store.forget(session.id, missing);
      drawNotice();
      session = store.state().open?.[session.id] ?? { ...session, qids: [], answers: {} };
    }
  }
  if (!questions.length) return problem('No questions here yet.', 'Try another chapter.', [chapters, 'Pick a chapter', 'btn btn-main']);
  state = store.read();
  const now = Date.now(), answers = {};
  for (const q of questions) {
    const a = session.answers[String(q.id)];
    if (!a || a.pending) continue;
    const row = state.retries[String(q.id)];
    answers[q.id] = { value: a.value, right: a.right, answer: a.answer, solution_html: a.solution_html, marks: a.marks, unit_id: a.unit_id, back_on: row ? inDays(row[1] - istDay(now)) : null };
  }
  const unit = session.unit;
  const before = unit == null ? null : (islands(units, state.tries.filter(row => row[5] !== session.id)).find(o => o.unit_id === unit)?.stage ?? 0);
  const stage = unit == null ? null : (islands(units, state.tries).find(o => o.unit_id === unit)?.stage ?? 0);
  const info = {
    id: session.id, unit_id: unit, stage_before: before, stage, questions, answers,
    title: $('.practice-bar strong').firstChild.textContent.trim(), map_url: data.map_url, again_url: data.again_url, exam: data.exam,
  };
  runPractice(info, sinkFor(info));
}

// Reloading a broken fetch goes through the start again, so a link with href="" reloads the page.
start();
