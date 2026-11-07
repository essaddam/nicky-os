'use strict';
const scriptUrl = document.currentScript.src;
const menu = document.querySelector('#menu');
const navigation = document.querySelector('#navigation');
menu?.addEventListener('click', () => {
  const open = menu.getAttribute('aria-expanded') !== 'true';
  menu.setAttribute('aria-expanded', String(open));
  navigation.classList.toggle('open', open);
});
document.querySelectorAll('main table').forEach(table => {
  const wrapper = document.createElement('div');
  wrapper.className = 'table-wrap';
  wrapper.tabIndex = 0;
  wrapper.setAttribute('role', 'region');
  wrapper.setAttribute('aria-label', 'Tableau à défilement horizontal');
  table.before(wrapper);
  wrapper.append(table);
});
document.querySelectorAll('aside nav a').forEach(link => {
  if (new URL(link.href).pathname === location.pathname) link.setAttribute('aria-current', 'page');
});
const normalize = text => text.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase();
let indexPromise;
function loadIndex() {
  if (window.V3_INDEX) return Promise.resolve(window.V3_INDEX);
  if (!indexPromise) indexPromise = new Promise((resolve, reject) => {
    const script = document.createElement('script');
    script.src = new URL('recherche.js', scriptUrl).href;
    script.onload = () => resolve(window.V3_INDEX);
    script.onerror = () => reject(new Error('index absent'));
    document.head.append(script);
  });
  return indexPromise;
}
document.querySelector('#recherche')?.addEventListener('submit', async event => {
  event.preventDefault();
  const output = document.querySelector('#resultats');
  const terms = normalize(document.querySelector('#q').value.trim()).split(/\s+/).filter(Boolean);
  output.replaceChildren();
  if (!terms.length) return;
  output.textContent = 'Recherche…';
  try {
    const index = await loadIndex();
    const results = index.filter(page => terms.every(term => normalize(page.title + ' ' + page.text).includes(term)))
      .sort((a, b) => Number(terms.every(term => normalize(b.title).includes(term))) - Number(terms.every(term => normalize(a.title).includes(term))));
    output.textContent = `${results.length} page(s) trouvée(s).`;
    const rootUrl = new URL(document.body.dataset.home, location.href);
    for (const page of results.slice(0, 25)) {
      const link = document.createElement('a');
      link.href = new URL(page.path, rootUrl).href;
      link.textContent = page.title;
      const snippet = document.createElement('small');
      const position = Math.max(0, normalize(page.text).indexOf(terms[0]) - 45);
      snippet.textContent = page.text.slice(position, position + 150) + '…';
      link.append(snippet);
      output.append(link);
    }
  } catch {
    output.textContent = 'Index de recherche indisponible. Le sommaire reste accessible.';
  }
});
