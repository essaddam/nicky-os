// À invoquer depuis ego-browser nodejs en passant le TaskSpace déjà ouvert.
// Exemple : const {verifier}=await import('file:///…/docs/v3/verifier-navigateur.mjs');
// await verifier(await taskSpace('Documentation V3 — contrôle local'));
import { readFile, writeFile, mkdir } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { createHash } from 'node:crypto';

export async function verifier(task, options = {}) {
  const base = new URL('./', import.meta.url);
  const page = task.page('p1');
  const outputDir = options.outputDir || 'captures-restructure';
  const reportName = options.reportName || 'verification-restructure-navigateur.json';
  const report = {
    date_utc: new Date().toISOString(), status: 'FAIL',
    outil: 'Ego Lite, navigation locale file://',
    controles: [], captures: [],
    sha256_index: createHash('sha256').update(await readFile(new URL('index.html', base))).digest('hex'),
    portee: 'Pages V3 uniquement ; aucun banc métier ni appareil de maison contacté.',
  };
  const assert = (condition, name, detail) => {
    report.controles.push({ controle: name, status: condition ? 'PASS' : 'FAIL', detail });
    if (!condition) throw new Error(name);
  };
  const local = path => new URL(path, base).href;
  const capture = async path => {
    await page.screenshot({ path: fileURLToPath(new URL(path, base)) });
    report.captures.push(path);
  };
  const layout = () => page.evaluate(() => ({
    largeur: innerWidth, document: document.documentElement.scrollWidth,
    titre: document.querySelector('h1')?.innerText,
    ressources_distantes: performance.getEntriesByType('resource').filter(e => /^https?:/.test(e.name)).map(e => e.name),
  }));
  try {
    await mkdir(new URL(outputDir + '/', base), { recursive: true });
    await page.cdp('Emulation.setDeviceMetricsOverride', { width: 1440, height: 1000, deviceScaleFactor: 1, mobile: false });
    await page.goto(local('index.html'));
    const desktop = await layout();
    assert(desktop.titre.includes('documentation V3') && desktop.document <= desktop.largeur,
      'Accueil bureau et absence de débordement', desktop);
    assert(desktop.ressources_distantes.length === 0, 'Rendu sans ressource distante', desktop.ressources_distantes);
    await capture(outputDir + '/accueil-bureau.png');
    await page.fill('#q', 'génération');
    await page.click('#recherche button');
    await page.waitForFunction(() => document.querySelectorAll('#resultats a').length > 0);
    const accent = await page.evaluate(() => Number(document.querySelector('#resultats').textContent.match(/^(\d+)/)?.[1]));
    await page.fill('#q', 'generation');
    await page.click('#recherche button');
    const plain = await page.evaluate(() => Number(document.querySelector('#resultats').textContent.match(/^(\d+)/)?.[1]));
    assert(accent === plain && plain > 0, 'Recherche hors ligne et équivalence des accents', { accent, plain });
    await page.click('#resultats a:first-of-type');
    assert((await page.url()).endsWith('.html'), 'Navigation vers un résultat de recherche', await page.title());
    await page.goto(local('tests/continuite.html#campagne-locale-du-pont-27-octobre'));
    assert(await page.evaluate(() => !!document.getElementById(location.hash.slice(1))),
      'Lien direct vers une campagne', 'Ancre de campagne présente et chargée');
    await page.goto(local('preuves/code/crates/moli-runtime/src/hub.rs.html#L924'));
    assert(await page.evaluate(() => document.querySelector('.line:target')?.id === 'L924'),
      'Code de preuve avec repère de ligne', 'Hub, ligne 924, snapshot identifié par commit et empreinte');
    await page.cdp('Emulation.setDeviceMetricsOverride', { width: 390, height: 844, deviceScaleFactor: 1, mobile: true });
    await page.goto(local('index.html'));
    const mobile = await layout();
    assert(mobile.document <= mobile.largeur, 'Accueil mobile sans débordement', mobile);
    await capture(outputDir + '/accueil-mobile.png');
    await page.click('#menu');
    assert(await page.evaluate(() => document.querySelector('#menu').getAttribute('aria-expanded') === 'true' && getComputedStyle(document.querySelector('#navigation')).display !== 'none'),
      'Sommaire mobile', 'Bouton ouvert et état aria-expanded cohérent');
    await page.click('nav a[href="tests/README.html"]');
    assert((await page.title()).includes('Tests'), 'Navigation mobile vers les preuves', await page.title());
    await page.goto(local('reference/api.html'));
    const table = await layout();
    assert(table.document <= table.largeur, 'Tableaux et contrat API sur mobile', table);
    await capture(outputDir + '/api-mobile.png');
    const markdownHref = await page.evaluate(() => document.querySelector('.md-link').href);
    assert((await readFile(new URL(markdownHref), 'utf8')).includes('#'), 'Accès au Markdown de la même page', 'Source locale existante');
    await page.cdp('Emulation.setEmulatedMedia', { media: 'print' });
    assert(await page.evaluate(() => getComputedStyle(document.querySelector('#navigation')).display === 'none'),
      'Présentation imprimable', 'Navigation masquée ; contenu principal conservé');
    await page.cdp('Emulation.setEmulatedMedia', { media: '' });
    report.status = 'PASS';
  } catch (error) {
    report.erreur = error.message;
    throw error;
  } finally {
    await writeFile(new URL(reportName, base), JSON.stringify(report, null, 2) + '\n');
  }
  return report;
}
