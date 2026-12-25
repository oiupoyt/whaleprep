// Progress kept on this device for a visitor. Time is passed in so the rules stay testable.
export const KEY = 'whaleprep-guest';
// JEE Main and Advanced share a store. NEET has its own, so the two never mix.
export const keyFor = exam => (exam === 'neet' ? `${KEY}-neet` : KEY);
export const NOTICE = 'This browser is not keeping your progress.';

const MAX_TRIES = 5000, MAX_OPEN = 5, RECENT = 20, STUDY_DAY = 10, IST_OFFSET = 330 * 60_000, DAY = 24 * 3_600_000;
const mod = (n, m) => ((n % m) + m) % m;
const uid = unit => unit.id ?? unit.unit_id;

export const istDay = ms => Math.floor((ms + IST_OFFSET) / DAY);
export const inDays = days => (days <= 0 ? 'today' : days === 1 ? 'tomorrow' : `in ${days} days`);
export const daysAgo = days => (days <= 0 ? 'today' : days === 1 ? 'yesterday' : `${days} days ago`);

function stageOf(right, tries) {
  if (!tries) return 0;
  const share = right * 100;
  if (share < 40 * tries) return 1;
  if (share < 55 * tries) return 2;
  if (share < 70 * tries || tries < 10) return 3;
  return 4;
}

export const stage = right => stageOf(right.filter(Boolean).length, right.length);

function records(tries) {
  const found = new Map();
  tries.forEach((row, index) => {
    const id = row[1], seen = found.get(id);
    const record = seen || { unit: id, rows: [], last_at: -Infinity, last_index: -1 };
    if (!seen) found.set(id, record);
    record.rows.push({ row, index });
    record.last_at = Math.max(record.last_at, row[4]);
    record.last_index = Math.max(record.last_index, index);
  });
  for (const record of found.values()) {
    record.rows.sort((a, b) => b.row[4] - a.row[4] || b.index - a.index);
    record.total = record.rows.length;
    record.rows = record.rows.slice(0, RECENT);
    record.right = record.rows.filter(({ row }) => row[2]).length;
    record.stage = stageOf(record.right, record.rows.length);
    record.lit = record.stage === 4;
    record.lost = record.rows.reduce((sum, { row }) => sum + (row[2] ? 0 : 4 - row[3]), 0);
    record.accuracy = Math.floor(100 * record.right / record.rows.length);
  }
  return found;
}

export function islands(units, tries) {
  const found = records(tries);
  return units.map(unit => {
    const record = found.get(uid(unit));
    return {
      unit_id: uid(unit), name: unit.name, subject: unit.subject,
      stage: record ? record.stage : 0, accuracy: record ? record.accuracy : null, tries: record ? record.total : 0,
    };
  });
}

export function current(units, tries) {
  const found = records(tries);
  let best = null;
  for (const unit of units) {
    const record = found.get(uid(unit));
    if (record && (!best || record.last_at > best.last_at || (record.last_at === best.last_at && record.last_index > best.last_index))) best = record;
  }
  return best ? best.unit : null;
}

function repeatedUnit(tries) {
  const sessions = new Map();
  tries.forEach((row, index) => {
    // Retry sessions are left out by the same rule as the member pages.
    const id = row[5];
    if (id == null) return;
    let session = sessions.get(id);
    if (!session) sessions.set(id, session = { unit: row[1], mixed: false, at: row[4], index });
    if (row[1] !== session.unit) session.mixed = true;
    if (row[4] > session.at || (row[4] === session.at && index > session.index)) { session.at = row[4]; session.index = index; }
  });
  const list = [...sessions.values()].filter(session => !session.mixed).sort((a, b) => b.at - a.at || b.index - a.index);
  return list.length > 1 && list[0].unit === list[1].unit ? list[0].unit : null;
}

export function nextStop(units, tries, now) {
  if (!units.length) return null;
  const found = records(tries), today = istDay(now);
  const losing = [], resting = [], untried = [];
  for (const unit of units) {
    const record = found.get(uid(unit));
    if (!record) untried.push(unit);
    else if (record.lost > 0 && !record.lit) losing.push([unit, record]);
    else resting.push([unit, record]);
  }
  losing.sort((a, b) => b[1].lost - a[1].lost);
  resting.sort((a, b) => Number(a[1].lit) - Number(b[1].lit) || a[1].last_at - b[1].last_at);
  const loss = record => record.rows.length === 1
    ? `You lost ${record.lost} marks on your last question here.`
    : `You lost ${record.lost} marks in your last ${record.rows.length} questions here.`;
  const candidates = [
    ...losing.map(([unit, record]) => ({ unit_id: uid(unit), unit: unit.name, reason: loss(record) })),
    ...untried.map(unit => ({ unit_id: uid(unit), unit: unit.name, reason: 'You have not tried this chapter yet.' })),
    ...resting.map(([unit, record]) => ({ unit_id: uid(unit), unit: unit.name, reason: `You last practised this ${daysAgo(today - istDay(record.last_at))}.` })),
  ];
  const repeated = repeatedUnit(tries);
  return candidates.find(candidate => candidate.unit_id !== repeated) || candidates[0] || null;
}

export function mistakes(retries, now) {
  const today = istDay(now), counts = new Map();
  for (const key of Object.keys(retries)) {
    const days = Math.max(retries[key][1] - today, 0);
    counts.set(days, (counts.get(days) || 0) + 1);
  }
  return [...counts].sort((a, b) => a[0] - b[0]);
}

export function due(retries, now) {
  const list = mistakes(retries, now);
  return list.length && list[0][0] === 0 ? list[0][1] : 0;
}

export function week(tries, goal, now) {
  const today = istDay(now);
  const monday = today - mod(today + 3, 7);
  const start = monday * DAY - IST_OFFSET;
  const days = new Map();
  for (const row of tries) {
    if (row[4] < start) continue;
    const offset = Math.floor((row[4] - start) / DAY);
    days.set(offset, (days.get(offset) || 0) + 1);
  }
  let done = 0;
  for (const count of days.values()) if (count >= STUDY_DAY) done++;
  return { done, goal };
}

export function record(retries, qid, right, day) {
  const out = { ...retries }, key = String(qid), old = out[key];
  if (!right) {
    out[key] = [0, day + 1, day];
  } else if (old && old[1] <= day) {
    if (old[0] > 0) delete out[key];
    else out[key] = [1, day + 3, day];
  }
  return out;
}

export function choose(ids, tries, count = 10) {
  const last = new Map();
  for (const row of tries) {
    const seen = last.get(row[0]);
    if (seen === undefined || row[4] > seen) last.set(row[0], row[4]);
  }
  const order = new Map(ids.map((id, index) => [id, index]));
  const fresh = ids.filter(id => !last.has(id));
  const seen = ids.filter(id => last.has(id)).sort((a, b) => last.get(a) - last.get(b) || order.get(a) - order.get(b));
  return [...fresh, ...seen].slice(0, count);
}

export function dueIds(retries, now, count = 10) {
  const today = istDay(now);
  return Object.keys(retries)
    .filter(qid => retries[qid][1] <= today)
    .sort((a, b) => retries[a][1] - retries[b][1] || Number(a) - Number(b))
    .slice(0, count)
    .map(Number);
}

export const empty = (goal = 5) => ({ v: 1, tries: [], retries: {}, open: {}, goal });

export function begin(state, unit, qids, now, id = String(now)) {
  const key = String(id), open = { ...(state.open || {}) };
  delete open[key];
  open[key] = { id: key, unit, qids: [...qids], answers: {} };
  const keys = Object.keys(open);
  for (const old of keys.slice(0, Math.max(0, keys.length - MAX_OPEN))) delete open[old];
  return { ...state, open };
}

function sessionOf(state, id) {
  return state.open?.[String(id)] || null;
}

export function answer(state, sessionId, qid, value) {
  const id = String(sessionId), open = sessionOf(state, id), key = String(qid);
  if (!open || (open.answers[key] && open.answers[key].pending !== true) || !open.qids.some(id => String(id) === key)) return state;
  return { ...state, open: { ...state.open, [id]: { ...open, answers: { ...open.answers, [key]: { value, pending: true } } } } };
}

export function pending(state, sessionId) {
  const sessions = sessionId == null ? Object.values(state.open || {}) : [sessionOf(state, sessionId)].filter(Boolean);
  const out = [];
  for (const open of sessions) {
    for (const [qid, entry] of Object.entries(open.answers || {})) {
      if (entry.pending === true) out.push({ session: open.id, qid: Number(qid), value: entry.value });
    }
  }
  return out;
}

export function mark(state, sessionId, qid, reply, now) {
  const id = String(sessionId), open = sessionOf(state, id), key = String(qid), entry = open?.answers?.[key];
  if (!open || !entry || entry.pending !== true) return state;
  const session = open.unit == null ? null : open.id;
  if (session !== null && state.tries.some(row => String(row[0]) === key && row[5] === session)) return state;
  const tries = [...state.tries, [Number(qid), reply.unit_id, reply.right, reply.marks, now, session]].slice(-MAX_TRIES);
  const retries = record(state.retries, Number(qid), reply.right, istDay(now));
  const done = { value: entry.value, right: reply.right, answer: reply.answer, solution_html: reply.solution_html, marks: reply.marks, unit_id: reply.unit_id };
  return { ...state, tries, retries, open: { ...state.open, [id]: { ...open, answers: { ...open.answers, [key]: done } } } };
}

const finished = open => open.qids.every(id => { const entry = open.answers[String(id)]; return entry && entry.pending !== true; });

export function resume(state, unit) {
  const matching = Object.values(state.open || {}).filter(open => (unit == null ? open.unit == null : open.unit === unit));
  for (let i = matching.length - 1; i >= 0; i--) if (!finished(matching[i])) return matching[i];
  return null;
}

export function forget(state, sessionId, ids) {
  const gone = new Set(ids.map(String));
  if (!gone.size) return state;
  const retries = { ...state.retries };
  let changed = false;
  for (const id of gone) if (Object.hasOwn(retries, id)) { delete retries[id]; changed = true; }
  const id = String(sessionId), open = sessionOf(state, id);
  let nextOpen = state.open;
  if (open && (open.qids.some(qid => gone.has(String(qid))) || Object.keys(open.answers).some(qid => gone.has(qid)))) {
    nextOpen = { ...state.open, [id]: {
      ...open,
      qids: open.qids.filter(qid => !gone.has(String(qid))),
      answers: Object.fromEntries(Object.entries(open.answers).filter(([qid]) => !gone.has(qid))),
    } };
    changed = true;
  }
  return changed ? { ...state, retries, open: nextOpen } : state;
}

const plain = value => value !== null && typeof value === 'object' && !Array.isArray(value);
const finite = value => typeof value === 'number' && Number.isFinite(value);
const rowValid = row => Array.isArray(row) && row.length === 6 && finite(row[0]) && finite(row[1])
  && typeof row[2] === 'boolean' && finite(row[3]) && finite(row[4]) && (row[5] === null || typeof row[5] === 'string');
const retryValid = row => Array.isArray(row) && row.length === 3 && row.every(finite);
const answerValid = entry => plain(entry) && typeof entry.value === 'string'
  && (entry.pending === true || (typeof entry.right === 'boolean' && typeof entry.answer === 'string'
    && typeof entry.solution_html === 'string' && finite(entry.marks) && finite(entry.unit_id)));
const sessionValid = (key, open) => plain(open) && open.id === key && (open.unit === null || finite(open.unit))
  && Array.isArray(open.qids) && open.qids.every(finite) && plain(open.answers);

function normalize(state) {
  const open = state.open || {};
  const keys = Object.keys(open);
  const recent = keys.length > MAX_OPEN ? Object.fromEntries(keys.slice(-MAX_OPEN).map(key => [key, open[key]])) : open;
  return { ...state, tries: state.tries.slice(-MAX_TRIES), open: recent };
}

function clean(parsed) {
  if (!plain(parsed) || parsed.v !== 1 || !Array.isArray(parsed.tries) || !plain(parsed.retries)
    || !(parsed.open === null || plain(parsed.open)) || !finite(parsed.goal)) return { state: empty(), bad: true };
  let bad = false;
  const tries = parsed.tries.filter(row => { if (rowValid(row)) return true; bad = true; return false; });
  const retries = {};
  for (const [qid, row] of Object.entries(parsed.retries)) {
    if (/^\d+$/.test(qid) && retryValid(row)) retries[qid] = row; else bad = true;
  }
  const open = {};
  for (const [id, session] of Object.entries(parsed.open || {})) {
    if (!sessionValid(id, session)) { bad = true; continue; }
    const answers = {};
    for (const [qid, entry] of Object.entries(session.answers)) {
      if (/^\d+$/.test(qid) && answerValid(entry)) answers[qid] = entry; else bad = true;
    }
    open[id] = { ...session, answers };
  }
  return { state: normalize({ v: 1, tries, retries, open, goal: parsed.goal }), bad };
}

export function createStore(storage = globalThis.localStorage, key = KEY) {
  let state = empty(), kept = true, synced = true;

  function load() {
    try {
      const raw = storage.getItem(key);
      if (raw == null) { state = empty(); synced = true; return true; }
      const { state: cleaned, bad } = clean(JSON.parse(raw));
      state = cleaned;
      if (bad) { kept = false; synced = false; return false; }
      synced = true;
      return true;
    } catch {
      state = empty();
      kept = false;
      synced = false;
      return false;
    }
  }

  function probe() {
    if (!kept) return;
    const slot = `${key}:probe`;
    try {
      storage.setItem(slot, '1');
      storage.removeItem(slot);
    } catch {
      kept = false;
      synced = false;
    }
  }

  function write(change) {
    if (synced) load();
    const next = change(state);
    if (next === state) return state;
    state = normalize(next);
    if (kept) {
      try {
        storage.setItem(key, JSON.stringify(state));
      } catch {
        kept = false;
        synced = false;
      }
    }
    return state;
  }

  load();
  probe();
  return {
    state: () => state,
    read: () => { if (synced) load(); return state; },
    begin: (unit, qids, now, id) => write(current => begin(current, unit, qids, now, id)),
    answer: (sessionId, qid, value) => write(current => answer(current, sessionId, qid, value)),
    mark: (sessionId, qid, reply, now) => write(current => mark(current, sessionId, qid, reply, now)),
    forget: (sessionId, ids) => write(current => forget(current, sessionId, ids)),
    clear: () => {
      state = empty();
      kept = true;
      synced = true;
      try { storage.removeItem(key); } catch { kept = false; synced = false; }
      return state;
    },
    kept: () => kept,
    notice: () => (kept ? '' : NOTICE),
  };
}
