// Keeps exam answers safe between the page, this device and the server. No page access.
// The rule everything here serves: status() is 'saved' only when the server has confirmed what is on screen.

const RETRY = [1000, 2000, 4000, 8000, 15000];
const timers = { set: (f, ms) => { const t = setTimeout(f, ms); t.unref?.(); return t; }, clear: t => clearTimeout(t) };

// send(items, { final }) -> { status, body }; a throw counts as offline.
// load() -> the server's answers, read only when it holds a newer one than ours.
export function createStore({ attempt, answers, send, storage, now, load, timer = timers, pause = 250 }) {
  const prefix = `wp-exam:${attempt}:`, here = new Map(), confirmed = new Map(), dirty = new Set(), listeners = new Set();
  let trouble = null, failures = 0, kept = true, waiting = null, busy = null, draining = null, finishing = null, closed = null;

  // One storage key per question, so two tabs never write over each other's answers.
  const read = qid => { try { return JSON.parse(storage.getItem(prefix + qid)); } catch { return null; } };
  const keep = qid => {
    const mine = here.get(qid), old = read(qid);
    if (old?.seq > mine.seq) return;
    try { storage.setItem(prefix + qid, JSON.stringify(mine)); } catch { kept = false; }
  };
  const forget = (qid, seq = Infinity) => { try { if ((read(qid)?.seq ?? 0) <= seq) storage.removeItem(prefix + qid); } catch { /* nothing was stored */ } };
  const tell = (event = {}) => listeners.forEach(fn => { try { fn(event); } catch (e) { console.error(e); } });

  for (const [qid, a] of Object.entries(answers)) {
    const old = read(qid);
    here.set(qid, { ...a }); confirmed.set(qid, { ...a });
    if (old?.seq > a.seq) { here.set(qid, old); dirty.add(qid); } else forget(qid);
  }

  function status() {
    if (closed) return 'closed';
    if (trouble === 'signed-out') return trouble;
    if (!dirty.size) return 'saved';
    return trouble || 'saving';
  }

  function schedule(ms) {
    if (waiting) timer.clear(waiting);
    waiting = timer.set(() => { waiting = null; return flush(); }, ms);
  }

  // Jobs run one after another, so there is never more than one request open.
  function queue(job) {
    const run = busy ? busy.then(job) : job();
    busy = run;
    run.then(() => { if (busy === run) busy = null; });
    return run;
  }

  async function post(items, options) {
    let reply;
    try { reply = await send(items, options); } catch { reply = { status: 0 }; }
    const { status: code, body } = reply;
    if (code === 409) close(body?.result_url);
    else if (code === 401) trouble = 'signed-out';
    else if (code === 200) { if (trouble === 'signed-out') trouble = null; } else if (items.length && code !== 400 && code !== 422) trouble = 'device';
    return { code, body: body || {} };
  }

  function close(url) {
    closed = { url, late: dirty.size };
    if (waiting) timer.clear(waiting);
    for (const qid of here.keys()) forget(qid);
    dirty.clear();
    tell();
  }

  function retryLater() {
    if (trouble !== 'signed-out') trouble = 'device';
    schedule(RETRY[Math.min(failures++, RETRY.length - 1)]);
    tell();
  }

  function adopt(qid, a) {
    if (!(a?.seq > here.get(qid).seq)) return false;
    here.set(qid, { ...a });
    return true;
  }

  // Marks what the server confirmed. Returns false if it holds something newer that we could not read.
  async function confirm(items, saved) {
    const newer = [];
    let moved = false;
    for (const { qid: id, seq } of saved || []) {
      const qid = String(id), sent = items.find(i => String(i.qid) === qid);
      if (!sent || seq < sent.seq) continue;
      if (seq > sent.seq) { newer.push(qid); continue; }
      moved = true;
      confirmed.set(qid, { value: sent.value, marked: sent.marked, ms: sent.ms, seq });
      forget(qid, seq);
      if (here.get(qid).seq === seq) dirty.delete(qid);
    }
    if (newer.length) {
      let theirs = null;
      try { theirs = await load?.(); } catch { /* handled below: nothing was read */ }
      const changed = [];
      for (const qid of newer) if (theirs?.[qid]) {
        confirmed.set(qid, { ...theirs[qid] });
        if (adopt(qid, theirs[qid])) { dirty.delete(qid); forget(qid, theirs[qid].seq); changed.push(qid); moved = true; }
      }
      if (changed.length) tell({ changed });
    }
    return moved;
  }

  // The server refused this answer for good, so go back to the last one it accepted.
  function refuse(qid, error) {
    const { seq } = here.get(qid);
    here.set(qid, { ...confirmed.get(qid), seq });
    dirty.delete(qid); forget(qid, seq);
    tell({ changed: [qid], refused: { qid, error: error || 'That answer was not accepted.' } });
  }

  async function drain() {
    let alone = false;
    tell();
    while (dirty.size && !closed) {
      const items = [...dirty].slice(0, alone ? 1 : undefined).map(qid => ({ qid: Number(qid), ...here.get(qid) }));
      const { code, body } = await post(items);
      if (closed) return;
      if (code === 400 || code === 422) {
        if (items.length > 1) alone = true; else refuse(String(items[0].qid), body.error);
        continue;
      }
      if (code !== 200 || !await confirm(items, body.saved)) return retryLater();
      trouble = null; failures = 0;
      tell();
    }
  }

  function flush() {
    if (draining) return draining;
    if (closed || !dirty.size) return Promise.resolve();
    if (waiting) { timer.clear(waiting); waiting = null; }
    draining = queue(drain);
    return draining.then(() => { draining = null; });
  }

  async function submit() {
    if (!closed) {
      const all = [...here].filter(([, a]) => a.seq > 0).map(([qid, a]) => ({ qid: Number(qid), ...a }));
      let reply = await post(all, { final: true });
      // Everything is already saved, so an answer the server objects to now must not stop the paper closing.
      if ((reply.code === 400 || reply.code === 422) && !dirty.size) reply = await post([], { final: true });
      if (reply.code === 200) { dirty.clear(); close(reply.body.result_url); } else if (!closed) { tell(); return { ok: false, status: status(), error: reply.body.error || '' }; }
    }
    return { ok: true, ...closed };
  }

  if (dirty.size) { trouble = 'device'; schedule(0); }

  return {
    // Time spent travels with the next real change. Sent alone it could put a stale answer on top of a newer one.
    set(qid, patch) {
      qid = String(qid);
      const old = here.get(qid);
      if (closed || !old) return;
      const next = { ...old, ...patch };
      if (next.value === old.value && next.marked === old.marked) { here.set(qid, next); return; }
      next.seq = Math.max(Math.floor(now()), old.seq + 1);
      here.set(qid, next); dirty.add(qid); keep(qid);
      if (!trouble || !waiting) schedule(pause);
      tell({ changed: [qid] });
    },
    get: qid => ({ ...here.get(String(qid)) }),
    flush,
    // Asks the server even when there is nothing to send: is the paper still open, are we signed in?
    async check() {
      if (dirty.size) return flush();
      if (!closed) { await queue(() => post([])); tell(); }
    },
    finish() {
      finishing ??= flush().then(() => queue(submit)).finally(() => { finishing = null; });
      return finishing;
    },
    // Another tab stored an answer. Take it if it is newer, and confirm it with the server ourselves.
    sync(key, text) {
      if (closed || !key?.startsWith(prefix) || !text) return;
      const qid = key.slice(prefix.length);
      let theirs; try { theirs = JSON.parse(text); } catch { return; }
      if (!here.has(qid) || !adopt(qid, theirs)) return;
      dirty.add(qid);
      if (!trouble || !waiting) schedule(2000);
      tell({ changed: [qid] });
    },
    status,
    kept: () => kept,
    result: () => closed,
    subscribe(fn) { listeners.add(fn); return () => listeners.delete(fn); },
  };
}
