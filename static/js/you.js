// The account page: theme, and deleting the account.
import { setTheme } from './theme.js';
import { postJson } from './post.js';

const box = document.querySelector('#delete-dialog');
document.querySelector('[data-delete]').addEventListener('click', () => box.showModal());
document.querySelector('[data-keep]').addEventListener('click', () => box.close());
document.querySelector('[data-delete-form]').addEventListener('submit', () => {
  // The front page clears this device once the account is really gone. If deleting fails, unsent answers are still here.
  try { sessionStorage.setItem('wp-deleting', Date.now()); } catch { /* nothing is stored */ }
});
document.querySelector('[data-theme-choice]').addEventListener('change', e => setTheme(e.target.value));

const keys = document.querySelector('[data-keys]'), said = document.querySelector('[data-keys-said]');
keys.addEventListener('change', async () => {
  let saved = false;
  said.textContent = '';
  try { saved = (await postJson('/api/keys', { on: keys.checked })).status < 300; } catch { /* said below */ }
  if (saved) return;
  keys.checked = !keys.checked;
  said.textContent = 'That did not save. Try again.';
});
