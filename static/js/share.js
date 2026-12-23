// A link to a paper, with a button that copies it, or opens the phone's own share sheet.
import { make } from './question.js';

export function shareBox(host, path, title) {
  const url = new URL(path, location.href).href;
  const field = make('input', { type: 'text', readOnly: true, value: url, 'data-share': '', 'aria-label': 'Link to this paper' });
  const said = make('p', { role: 'status', className: 'share-said' });
  const copy = make('button', { type: 'button', className: 'btn' }, 'Copy link');
  field.addEventListener('focus', () => field.select());
  copy.addEventListener('click', async () => {
    try { await navigator.clipboard.writeText(url); said.textContent = 'Copied.'; } catch { field.focus(); said.textContent = 'Press and hold the link to copy it.'; }
  });
  const box = make('div', { className: 'share field' }, field, copy);
  if (navigator.share) {
    const send = make('button', { type: 'button', className: 'btn' }, 'Share');
    send.addEventListener('click', () => navigator.share({ title, url }).catch(() => { /* closed without sharing */ }));
    box.append(send);
  }
  host.replaceChildren(box, said);
}
