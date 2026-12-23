// Posts JSON and gives { status, body }. A request that hangs is dropped, so it cannot hold up the next one.
export async function postJson(path, body, { wait = 15_000, keepalive = false } = {}) {
  const stop = new AbortController(), timer = setTimeout(() => stop.abort(), wait);
  try {
    const reply = await fetch(path, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body), credentials: 'same-origin', keepalive, signal: stop.signal });
    return { status: reply.status, body: await reply.json().catch(() => null) };
  } finally { clearTimeout(timer); }
}
