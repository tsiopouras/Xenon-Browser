// Every dialog of Xenon's pages: Enter presses its main button, Escape or a click beside it closes it.
document.addEventListener('keydown', e => {
  const d = document.querySelector('dialog[open]');
  if (!d) return;
  if (e.key === 'Escape') { e.preventDefault(); d.close(); }
  if (e.key === 'Enter' && e.target.matches('input')) { e.preventDefault(); d.querySelector('.primary')?.click(); }
});
document.addEventListener('mousedown', e => {
  if (e.target.tagName !== 'DIALOG') return;
  const r = e.target.getBoundingClientRect();
  if (e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom) e.target.close();
});
