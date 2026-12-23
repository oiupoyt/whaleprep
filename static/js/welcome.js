// First visit: show the chapters for the chosen class and stop at three.
const form = document.querySelector('#welcome'), rows = [...form.querySelectorAll('[data-unit]')], box = row => row.querySelector('input');

function draw() {
  const eleven = form.elements.class.value === '11';
  for (const row of rows) {
    row.hidden = eleven && row.dataset.grade === '12';
    if (row.hidden) box(row).checked = false;
  }
  const picked = rows.filter(r => box(r).checked).length;
  for (const row of rows) box(row).disabled = !box(row).checked && picked >= 3;
  form.querySelector('[data-count]').textContent = `${picked} of 3 picked`;
}
form.addEventListener('change', draw);
addEventListener('pageshow', draw);
draw();
