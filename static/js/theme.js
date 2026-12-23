// The server reads the `theme` cookie and writes data-theme into the page, so the choice never flashes.
export const flipped = (theme, deviceDark) => {
  const want = (theme === 'auto' ? deviceDark : theme === 'dark') ? 'light' : 'dark';
  return want === (deviceDark ? 'dark' : 'light') ? 'auto' : want;
};

if (typeof document !== 'undefined') {
  document.addEventListener('click', e => {
    if (!e.target.closest?.('[data-theme-switch]')) return;
    const root = document.documentElement, theme = flipped(root.dataset.theme || 'auto', matchMedia('(prefers-color-scheme: dark)').matches);
    root.dataset.theme = theme;
    document.cookie = `theme=${theme}; path=/; max-age=31536000; samesite=lax${location.protocol === 'https:' ? '; secure' : ''}`;
  });
}
