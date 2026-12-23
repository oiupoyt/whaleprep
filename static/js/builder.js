// Making a paper: every change asks the server how many questions match, so nobody gets a shorter paper than they asked for.
import { shareBox } from './share.js';

const $ = sel => document.querySelector(sel);
const form = $('#builder'), match = $('[data-match]'), most = $('[data-most]'), problem = $('[data-problem]'), ready = $('[data-ready]'), button = form.querySelector('.btn-main');
const LIMITS = { count: [5, 90, 'questions'], minutes: [5, 180, 'minutes'] };
const picked = name => [...form.querySelectorAll(`[name=${name}]:checked`)].map(e => e.value);
const number = name => Number(form.elements[name].value);
const inRange = name => Number.isInteger(number(name)) && number(name) >= LIMITS[name][0] && number(name) <= LIMITS[name][1];

const want = () => ({ units: picked('units').map(Number), count: number('count'), minutes: number('minutes'), difficulty: picked('difficulty'), years: picked('years').map(Number), unseen_only: form.elements.unseen_only.checked });

async function post(path, body) {
  const reply = await fetch(path, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body), credentials: 'same-origin', signal: AbortSignal.timeout?.(15_000) });
  return { status: reply.status, body: await reply.json().catch(() => null) };
}

const words = n => `${n.toLocaleString('en-IN')} ${n === 1 ? 'question matches' : 'questions match'}`;
let asked = 0, available = null, timer;

function drawMatch() {
  if (available == null) return;
  const short = inRange('count') && available < number('count');
  match.textContent = short ? `${words(available)}, and you asked for ${number('count')}.` : `${words(available)}.`;
  match.classList.toggle('short', short);
  most.hidden = !short || available < LIMITS.count[0];
  most.textContent = `Use ${available}`;
}

async function count() {
  const turn = ++asked;
  let reply;
  try { reply = await post('/api/papers/count', want()); } catch { reply = { status: 0 }; }
  if (turn !== asked) return; // a later change has its own answer on the way
  available = reply.status === 200 ? reply.body.available : null;
  if (available == null) { most.hidden = true; match.textContent = reply.status === 401 ? 'You have been signed out. Reload the page to sign in again.' : 'Could not count the questions. Check your connection.'; } else drawMatch();
}
const countSoon = () => { clearTimeout(timer); timer = setTimeout(count, 200); };

function checkRange(name) {
  const [low, high, what] = LIMITS[name], input = form.elements[name], help = $(`#${name}-help`), ok = inRange(name);
  input.setAttribute('aria-invalid', !ok);
  input.closest('.field').classList.toggle('wrong', !ok);
  help.textContent = ok ? `${low} to ${high}` : `Choose between ${low} and ${high} ${what}`;
  return ok;
}

function drawWholes() {
  for (const s of form.querySelectorAll('[data-subject]')) {
    const units = [...s.querySelectorAll('[name=units]')], on = units.filter(u => u.checked).length, whole = s.querySelector('[data-whole]');
    whole.checked = on === units.length; whole.indeterminate = on > 0 && on < units.length;
  }
}

form.addEventListener('change', e => {
  if (e.target.matches('[data-whole]')) for (const u of e.target.closest('[data-subject]').querySelectorAll('[name=units]')) u.checked = e.target.checked;
  drawWholes();
  if (e.target.name in LIMITS) checkRange(e.target.name); else countSoon();
});
form.addEventListener('input', e => { problem.hidden = true; if (e.target.name === 'count') drawMatch(); });
most.addEventListener('click', () => { form.elements.count.value = Math.min(available, LIMITS.count[1]); checkRange('count'); drawMatch(); button.focus(); });

const say = text => { problem.textContent = text; problem.hidden = false; };
form.addEventListener('submit', async e => {
  e.preventDefault();
  const bad = Object.keys(LIMITS).filter(name => !checkRange(name));
  if (bad.length) return form.elements[bad[0]].focus();
  if (button.getAttribute('aria-busy') === 'true') return;
  clearTimeout(timer);
  problem.hidden = true;
  button.setAttribute('aria-busy', 'true');
  const w = want();
  let reply;
  try { reply = await post('/api/papers', w); } catch { reply = { status: 0 }; }
  button.removeAttribute('aria-busy');
  if (reply.status === 422) { count(); return say(reply.body?.error || 'Those choices did not work. Change them and try again.'); }
  if (reply.status === 401) return say('You have been signed out. Reload the page to sign in again.');
  if (reply.status !== 200) return say('Could not reach WhalePrep. Nothing was made. Try again.');
  $('[data-about]').textContent = `${w.count} questions, ${w.minutes} minutes.`;
  $('[data-start]').action = reply.body.start_url;
  if (reply.body.share_url) shareBox($('[data-share-box]'), reply.body.share_url, 'A JEE Main paper on WhalePrep');
  form.hidden = true; ready.hidden = false;
  $('#ready-title').focus();
});
$('[data-again]').addEventListener('click', () => { ready.hidden = true; form.hidden = false; countSoon(); form.elements.count.focus(); });

drawWholes();
count();
