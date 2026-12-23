// The account page: theme, and deleting the account.
import { setTheme } from './theme.js';

const box = document.querySelector('#delete-dialog');
document.querySelector('[data-delete]').addEventListener('click', () => box.showModal());
document.querySelector('[data-keep]').addEventListener('click', () => box.close());
document.querySelector('[data-delete-form]').addEventListener('submit', () => {
  try { for (const key of Object.keys(localStorage)) if (key.startsWith('wp-')) localStorage.removeItem(key); sessionStorage.clear(); } catch { /* nothing is stored */ }
});
document.querySelector('[data-theme-choice]').addEventListener('change', e => setTheme(e.target.value));
