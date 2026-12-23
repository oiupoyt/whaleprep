// Time left in an exam, worked out from the server's clock. No page access.

export function createClock({ now, deadline, date = Date.now, tick = () => performance.now() }) {
  let base = { now, date: date(), tick: tick() };
  const byDate = () => date() - base.date, byTick = () => tick() - base.tick;
  // The page timer can stop while a phone sleeps, and the device clock can be changed. The larger of the two is never too generous.
  const serverNow = () => base.now + Math.max(byDate(), byTick());
  return {
    now: serverNow,
    left: () => deadline - serverNow(),
    // True when the two disagree. Then the server must be asked before a paper is closed for lack of time.
    unsure: () => Math.abs(byDate() - byTick()) > 3000,
    sync(serverTime, serverDeadline) {
      if (!Number.isFinite(serverTime)) return;
      base = { now: serverTime, date: date(), tick: tick() };
      if (Number.isFinite(serverDeadline)) deadline = serverDeadline;
    },
  };
}

export function show(ms) {
  const s = Math.max(0, Math.ceil(ms / 1000)), two = n => String(n).padStart(2, '0');
  return `${Math.floor(s / 3600)}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}`;
}

// What a screen reader should hear when time left goes from `before` to `after`; usually nothing.
export function notice(before, after) {
  if (after <= 0) return '';
  const m = [1, 5, 10, 30].find(n => before > n * 60_000 && after <= n * 60_000);
  return m ? `${m} minute${m === 1 ? '' : 's'} left` : '';
}
