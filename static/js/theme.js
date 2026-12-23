// The server reads the `theme` cookie and writes data-theme into the page, so the choice never flashes.
export const flipped = (theme, deviceDark) => {
  const want = (theme === 'auto' ? deviceDark : theme === 'dark') ? 'light' : 'dark';
  return want === (deviceDark ? 'dark' : 'light') ? 'auto' : want;
};

// Kept in a cookie for this browser, and with the account for the next one.
export function setTheme(theme) {
  document.documentElement.dataset.theme = theme;
  document.cookie = `theme=${theme}; path=/; max-age=31536000; samesite=lax${location.protocol === 'https:' ? '; secure' : ''}`;
  if (document.querySelector('.app.member')) fetch('/api/theme', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ theme }), credentials: 'same-origin', keepalive: true }).catch(() => { /* the cookie still holds it here */ });
}

if (typeof document !== 'undefined') {
  document.addEventListener('click', e => {
    if (!e.target.closest?.('[data-theme-switch]')) return;
    const theme = flipped(document.documentElement.dataset.theme || 'auto', matchMedia('(prefers-color-scheme: dark)').matches);
    setTheme(theme);
    const choice = document.querySelector(`[data-theme-choice] [value=${theme}]`);
    if (choice) choice.checked = true;
  });
}
