// Keeps exam answers safe between the page, this device and the server. No page access.
// The rule everything here serves: status() is 'saved' only when the server has confirmed what is on screen.

const RETRY = [1000, 2000, 4000, 8000, 15000];
const timers = { set: (f, ms) => { const t = setTimeout(f, ms); t.unref?.(); return t; }, clear: t => clearTimeout(t) };

// send(items, { final }) -> { status, body }; a throw counts as offline.
// load() -> the server's answers, for when a reply does not carry them.
// An item may hold `from`: the number of the answer it was marked on. Such an item changes only the mark, so
// the server's answer is read first and the mark goes on top of it.
export function createStore({ attempt, answers, send, storage, now, load, timer = timers, pause = 250 }) {
  const prefix = `wp-exam:${attempt}:`, here = new Map(), confirmed = new Map(), dirty = new Set(), listeners = new Set();
  let trouble = null, wrongAccount = false, failures = 0, kept = true, waiting = null, busy = null, draining = null, finishing = null, closed = null;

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

  const plain = (qid, { value, marked, ms, seq }) => ({ qid: Number(qid), value, marked, ms, seq });
  const touched = () => [...here].filter(([, a]) => a.seq > 0).map(([qid, a]) => plain(qid, a));

  async function post(items, options) {
    let reply;
    try { reply = await send(items, options); } catch { reply = { status: 0 }; }
    const { status: code, body } = reply;
    if (code === 409) close(body?.result_url, await late(options));
    else if (code === 401 || code === 404) { trouble = 'signed-out'; wrongAccount = code === 404; } // someone else's paper is "not found"
    else if (code === 200) { if (trouble === 'signed-out') trouble = null; } else if (items.length && code !== 400 && code !== 422) trouble = 'device';
    return { code, body: body || {} };
  }

  // How many answers missed the end. The server may have them all and only its reply was lost; it accepts a repeated submit then.
  async function late(options) {
    if (!dirty.size || options?.final) return dirty.size;
    try { return (await send(touched(), { final: true })).status === 200 ? 0 : dirty.size; } catch { return dirty.size; }
  }

  function close(url, missed) {
    closed = { url, late: missed };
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

  // Takes every answer the server holds that is newer than ours. False if they could not be read.
  async function catchUp(body) {
    // A reply lists them; the page holds them by question id.
    let theirs = Array.isArray(body.answers) ? body.answers.map(({ qid, value, marked, ms, seq }) => [String(qid), { value, marked, ms, seq }]) : null;
    if (!theirs) try { theirs = Object.entries(await load?.() || {}); } catch { return false; }
    const changed = [];
    for (const [qid, a] of theirs) {
      const mine = here.get(qid);
      if (!mine) continue;
      if (a.seq > confirmed.get(qid).seq) confirmed.set(qid, { ...a });
      if (dirty.has(qid) && mine.from != null) {
        if (a.seq > mine.from) { here.set(qid, { value: a.value, marked: mine.marked, ms: Math.max(a.ms, mine.ms), seq: Math.max(mine.seq, a.seq + 1), from: a.seq }); keep(qid); changed.push(qid); }
      } else if (adopt(qid, a)) { dirty.delete(qid); forget(qid, a.seq); changed.push(qid); }
    }
    if (changed.length) tell({ changed });
    return true;
  }

  // Marks what the server confirmed. Returns false if it holds something newer that we could not read.
  async function confirm(items, saved) {
    const newer = [];
    let moved = false;
    for (const { qid: id, seq } of Array.isArray(saved) ? saved : []) {
      const qid = String(id), sent = items.find(i => String(i.qid) === qid);
      if (!sent || seq < sent.seq) continue;
      if (seq > sent.seq) { newer.push(qid); continue; }
      moved = true;
      confirmed.set(qid, { value: sent.value, marked: sent.marked, ms: sent.ms, seq });
      forget(qid, seq);
      if (here.get(qid).seq === seq) { dirty.delete(qid); delete here.get(qid).from; }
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
    here.set(qid, { ...confirmed.get(qid), seq, from: undefined });
    dirty.delete(qid); forget(qid, seq);
    tell({ changed: [qid], refused: { qid, error: error || 'That answer was not accepted.' } });
  }

  async function drain() {
    let alone = false;
    tell();
    if ([...dirty].some(qid => here.get(qid).from != null)) {
      const { code, body } = await post([]);
      if (closed) return;
      if (code !== 200 || !await catchUp(body)) return retryLater();
    }
    while (dirty.size && !closed) {
      const items = [...dirty].slice(0, alone ? 1 : undefined).map(qid => plain(qid, here.get(qid)));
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
    return draining.finally(() => { draining = null; });
  }

  async function submit() {
    if (!closed) {
      let reply = await post(touched(), { final: true });
      // Everything is already saved, so an answer the server objects to now must not stop the paper closing.
      if ((reply.code === 400 || reply.code === 422) && !dirty.size) reply = await post([], { final: true });
      if (reply.code === 200 && reply.body.result_url) close(reply.body.result_url, 0);
      else if (!closed) { if (reply.code === 200) trouble = 'device'; tell(); return { ok: false, status: status(), error: reply.body.error || '' }; }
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
      if (next.value !== old.value) delete next.from; else if (!dirty.has(qid)) next.from = old.seq;
      next.seq = Math.max(Math.floor(now()), old.seq + 1);
      here.set(qid, next); dirty.add(qid); keep(qid);
      if (!trouble || !waiting) schedule(pause);
      tell({ changed: [qid] });
    },
    get: qid => ({ ...here.get(String(qid)) }),
    flush,
    // Sends what is waiting, then asks: is the paper still open, are we signed in, was anything answered elsewhere?
    async check() {
      await flush();
      if (closed || dirty.size) return;
      await queue(async () => { const { code, body } = await post([]); if (code === 200) await catchUp(body); });
      tell();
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
    wrongAccount: () => wrongAccount,
    kept: () => kept,
    result: () => closed,
    subscribe(fn) { listeners.add(fn); return () => listeners.delete(fn); },
  };
}
