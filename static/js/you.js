// The account page: theme, and deleting the account.
import { setTheme } from './theme.js';
import { postJson } from './post.js';

const box = document.querySelector('#delete-dialog');
const steps = box.querySelectorAll('[data-step]'), word = box.querySelector('[data-word]'), last = box.querySelector('[data-last]');
const sure = () => word.value.trim().toUpperCase() === 'DELETE';
// Always from the first step, so nothing typed earlier is still there.
function step(n) {
  steps.forEach(part => { part.hidden = part.dataset.step !== String(n); });
  word.value = '';
  last.disabled = true;
}
document.querySelector('[data-delete]').addEventListener('click', () => { step(1); box.showModal(); });
box.querySelector('[data-continue]').addEventListener('click', () => { step(2); word.focus(); });
word.addEventListener('input', () => { last.disabled = !sure(); });
box.querySelectorAll('[data-keep]').forEach(b => b.addEventListener('click', () => box.close()));
document.querySelector('[data-delete-form]').addEventListener('submit', e => {
  if (!sure()) return e.preventDefault();
  // The front page clears this device once the account is really gone. If deleting fails, unsent answers are still here.
  try { sessionStorage.setItem('wp-deleting', Date.now()); } catch { /* nothing is stored */ }
});
// On a slow connection a choice can be made before this file has loaded, so look once at what is ticked already.
const themes = document.querySelector('[data-theme-choice]'), ticked = themes.querySelector(':checked')?.value;
themes.addEventListener('change', e => setTheme(e.target.value));
if (ticked && ticked !== document.documentElement.dataset.theme) setTheme(ticked);

const keys = document.querySelector('[data-keys]'), said = document.querySelector('[data-keys-said]');
async function saveKeys() {
  let saved = false;
  said.textContent = '';
  try { saved = (await postJson('/api/keys', { on: keys.checked })).status < 300; } catch { /* said below */ }
  if (saved) return;
  keys.checked = !keys.checked;
  said.textContent = 'That did not save. Try again.';
}
keys.addEventListener('change', saveKeys);
if (keys.checked === Boolean(document.querySelector('.app[data-no-keys]'))) saveKeys();
