import { expect, test } from '@playwright/test';
import { designProblems, designTests } from '../../kit/design.mjs';
import { legalTests } from '../../kit/legal.mjs';
import { startTests } from '../../kit/start.mjs';

import { NO_WORKER, addButton, card, fakePosters, pick, row } from './helpers.mjs';

test.beforeEach(({ page }) => fakePosters(page));

test('Film suchen, eintragen, ändern, löschen und zurückholen', async ({ page }) => {
  await page.goto('/#/tagebuch');
  await expect(page.getByText('Noch nichts eingetragen')).toBeVisible();
  const dialog = await pick(page, 'heat');
  await expect(dialog).toContainText('Heat');
  await dialog.getByLabel('Gesehen am').fill('2025-03-07');
  await dialog.locator('[data-star="4"]').click();
  await dialog.locator('[data-star="4"]').click();
  await dialog.getByLabel('Notiz').fill('mit Anna <3');
  await dialog.getByRole('button', { name: 'Speichern', exact: true }).click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(page.getByRole('heading', { name: 'März 2025' })).toBeVisible();
  await expect(row(page)).toContainText('1995 · 170 Min. · TMDB 7,9');
  await expect(row(page)).toContainText('3,5 ★');
  await expect(row(page).locator('img')).toHaveAttribute('src', 'https://image.tmdb.org/t/p/w154/949.jpg');

  await row(page).click();
  await expect(page.getByRole('heading', { name: 'Heat', level: 1 })).toBeVisible();
  await expect(row(page)).toContainText('7. März 2025');
  await expect(row(page)).toContainText('mit Anna <3');
  await row(page).click();
  const edit = page.getByRole('dialog', { name: 'Eintrag bearbeiten' });
  await expect(edit.getByLabel('Gesehen am')).toHaveValue('2025-03-07');
  await edit.getByLabel('Gesehen am').fill('2025-02-01');
  await edit.locator('[data-star="4"]').click();
  await edit.getByRole('button', { name: 'Speichern', exact: true }).click();
  await expect(row(page)).toContainText('1. Februar 2025');
  await expect(row(page)).not.toContainText('★');
  await expect(row(page)).toBeFocused();

  await row(page).click();
  await edit.getByRole('button', { name: 'Löschen' }).click();
  await expect(page.getByText('Noch nicht gesehen.')).toBeVisible();
  await page.locator('.toast', { hasText: 'gelöscht' }).getByRole('button').click();
  await expect(row(page)).toHaveCount(1);
});

test('Rückgängig geht auch auf einer anderen Seite', async ({ page }) => {
  await page.goto('/#/titel/film/949');
  await row(page).click();
  await page.getByRole('button', { name: 'Löschen' }).click();
  await page.goto('/#/mehr');
  const restored = page.waitForResponse('**/restore');
  await page.getByRole('button', { name: 'Rückgängig' }).click();
  await restored;
  await page.goto('/#/tagebuch');
  await expect(row(page)).toHaveCount(1);
  await expect(page.locator('.toast')).toHaveCount(0);
});

test('Doppeltipp auf die Lupe öffnet die Suche und wählt das Feld aus', async ({ browser, baseURL }) => {
  const context = await browser.newContext({ baseURL, viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  const page = await context.newPage();
  await fakePosters(page);
  const lens = page.locator('.bottom-nav a[data-tab="suche"]');
  const input = page.getByRole('searchbox');
  await page.goto('/#/tagebuch');
  await expect(page.getByRole('heading', { name: 'Tagebuch', level: 1 })).toBeVisible();
  await lens.tap();
  await lens.tap();
  await expect(input).toBeFocused();
  await page.keyboard.type('heat');
  await expect(row(page).first()).toContainText('Heat');

  // Ist die Suche schon offen, bleibt die Eingabe stehen und wird beim Tippen ersetzt.
  await input.blur();
  await lens.tap();
  await expect(input).toBeFocused();
  await expect(input).toHaveValue('heat');
  await page.keyboard.type('donau');
  await expect(input).toHaveValue('donau');
  await context.close();
});

test('Zweite Sichtung wird ein eigener Eintrag, Datum ist heute', async ({ page }) => {
  await page.goto('/#/suche?q=heat');
  await expect(row(page).first()).toContainText('Gesehen');
  await row(page).first().click();
  await page.getByRole('button', { name: 'Gesehen', exact: true }).click();
  const dialog = page.getByRole('dialog');
  const today = await page.evaluate(() => new Date().toLocaleDateString('sv-SE'));
  await expect(dialog.getByLabel('Gesehen am')).toHaveValue(today);
  await dialog.getByRole('button', { name: 'Speichern', exact: true }).click();
  await expect(row(page)).toHaveCount(2);
  await row(page).first().click();
  await page.getByRole('button', { name: 'Löschen' }).click();
  await expect(row(page)).toHaveCount(1);
});

test('Gefährliche und überlange Titel ohne Plakat bleiben Text', async ({ page }) => {
  await page.goto('/#/suche?q=donau');
  await expect(row(page)).toContainText('<img src=x onerror=alert(1)>');
  await expect(row(page)).not.toContainText('TMDB');
  await pick(page, 'donau');
  await page.getByRole('button', { name: 'Speichern', exact: true }).click();
  await expect(card(page).first()).toContainText('<img src=x onerror=alert(1)>');
  await expect(card(page).first().locator('.poster-shapes')).toContainText('<img src=x');
  await page.goto('/#/tagebuch');
  await expect(row(page).first()).toContainText('<img src=x onerror=alert(1)>');
  await expect(row(page).first().locator('.poster-shapes')).toContainText('<img src=x');
});

test('Suche: mehr Treffer, keine Treffer, Adresse, Fehler von TMDB', async ({ page }) => {
  await page.goto('/#/suche');
  const input = page.getByRole('searchbox');
  await input.fill('serienfilm');
  await expect(row(page)).toHaveCount(20);
  await page.getByRole('button', { name: 'Mehr Treffer' }).click();
  await expect(row(page)).toHaveCount(25);
  await expect(page.getByRole('button', { name: 'Mehr Treffer' })).toBeHidden();
  await page.reload();
  await expect(input).toHaveValue('serienfilm');
  await expect(row(page)).toHaveCount(20);
  await input.fill('xyzxyz');
  await expect(page.getByRole('status')).toHaveText('Nichts zu „xyzxyz“ gefunden.');
  await input.fill('ausfall');
  await expect(page.getByRole('alert')).toContainText('TMDB antwortet gerade nicht richtig.');
  await input.fill('');
  await expect(page.getByRole('alert')).toHaveCount(0);
});

test.describe(() => {
  test.use(NO_WORKER);
  test('Späte Treffer überschreiben die neue Suche nicht', async ({ page }) => {
    let release;
    const wait = new Promise((r) => { release = r; });
    await page.route('**/api/search?q=heat*', async (route) => { await wait; await route.continue().catch(() => {}); });
    await page.goto('/#/suche');
    const late = page.waitForRequest('**/api/search?q=heat*');
    await page.getByRole('searchbox').fill('heat');
    await late;
    await page.getByRole('searchbox').fill('matrix');
    await expect(row(page)).toContainText('Matrix');
    release();
    await page.waitForTimeout(300);
    await expect(row(page)).toContainText('Matrix');
  });
});

test('Ohne Plakat-Server stehen Formen und der Titel da', async ({ page }) => {
  await page.route('https://image.tmdb.org/**', (r) => r.abort());
  await page.goto('/#/tagebuch');
  await expect(row(page).last().locator('img')).toHaveCount(0);
  await expect(row(page).last().locator('.poster-shapes')).toHaveText('Heat');
});

test('Dialog hält den Fokus und gibt ihn zurück', async ({ page }) => {
  await page.goto('/#/tagebuch');
  await addButton(page).click();
  await expect(page.getByRole('dialog').getByRole('searchbox')).toBeFocused();
  for (let i = 0; i < 6; i++) {
    await page.keyboard.press('Tab');
    expect(await page.evaluate(() => !!document.activeElement.closest('.modal-dialog'))).toBe(true);
  }
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toBeHidden();
  await expect(addButton(page)).toBeFocused();
});

test('Abbrechen beim Eintragen führt zurück zu den Treffern', async ({ page }) => {
  await page.goto('/#/tagebuch');
  await pick(page, 'heat');
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog', { name: 'Film oder Serie' })).toBeVisible();
  await expect(page.locator('[data-film="0"]')).toBeFocused();
});

test('Dialoge halten die Designregeln auf dem kleinen Handy ein', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 640 });
  for (const query of ['heat', 'donau']) {
    await page.goto('/#/mehr');
    await page.reload();
    await addButton(page).click();
    await page.getByRole('dialog').getByRole('searchbox').fill(query);
    await expect(page.locator('[data-film="0"]')).toBeVisible();
    expect(await designProblems(page)).toEqual([]);
    await page.locator('[data-film="0"]').click();
    const box = await page.getByRole('dialog', { name: 'Film eintragen' }).boundingBox();
    expect(box.x >= 0 && box.x + box.width <= 320).toBe(true);
    expect(await designProblems(page)).toEqual([]);
  }
});

test.describe(() => {
  test.use(NO_WORKER);
  test('Späte Antwort überschreibt die neue Ansicht nicht', async ({ page }) => {
    let release;
    const wait = new Promise((r) => { release = r; });
    await page.route('**/api/diary', async (route) => { await wait; await route.continue().catch(() => {}); });
    await page.goto('/#/tagebuch');
    await page.goto('/#/mehr');
    await expect(page.getByRole('heading', { name: 'Mehr', level: 1 })).toBeVisible();
    release();
    await page.waitForTimeout(300);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Mehr');
  });
});

test.describe(() => {
  test.use(NO_WORKER);
  test('Fehler steht auf der Seite und lässt sich wiederholen', async ({ page }) => {
    await page.route('**/api/diary', (r) => r.fulfill({ status: 500, contentType: 'application/json', body: '{"message":"Kaputt."}' }));
    await page.goto('/#/tagebuch');
    await expect(page.getByRole('alert')).toContainText('Kaputt.');
    await page.unroute('**/api/diary');
    await page.getByRole('button', { name: 'Erneut versuchen' }).click();
    await expect(row(page)).toHaveCount(2);
  });
});

test.describe(() => {
  test.use(NO_WORKER);
  test('Abgelaufene Sitzung zeigt das Banner', async ({ page }) => {
    await page.route('**/api/diary', (r) => r.fulfill({ status: 401, contentType: 'application/json', body: '{}' }));
    await page.goto('/#/tagebuch');
    await expect(page.getByRole('button', { name: 'Neu anmelden' })).toBeVisible();
  });
});

test('Darstellung bleibt nach dem Neuladen, System folgt dem Gerät', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await page.goto('/#/darstellung');
  const night = () => page.evaluate(() => document.documentElement.classList.contains('is-night'));
  await page.getByRole('button', { name: 'Nacht' }).click();
  await page.reload();
  expect(await night()).toBe(true);
  await expect(page.getByRole('button', { name: 'Nacht' })).toHaveAttribute('aria-pressed', 'true');
  await page.getByRole('button', { name: 'System' }).click();
  expect(await night()).toBe(false);
  await page.emulateMedia({ colorScheme: 'dark' });
  await expect.poll(night).toBe(true);
});

test('Offline: Seite und erlaubte Daten bleiben lesbar', async ({ page, context }) => {
  await page.goto('/#/tagebuch');
  await page.evaluate(() => navigator.serviceWorker.ready);
  await page.waitForFunction(() => navigator.serviceWorker.controller);
  await page.reload();
  await expect(row(page)).toHaveCount(2);
  await expect.poll(() => page.evaluate(async () => !!(await (await caches.open('kit-data')).match('/api/diary')))).toBe(true);
  await context.setOffline(true);
  await page.reload();
  await expect(row(page)).toHaveCount(2);
  await expect(page.getByText('Offline. Du siehst gespeicherte Daten.')).toBeVisible();
});

test('Nutzerwechsel leert gespeicherte Daten', async ({ page }) => {
  await page.goto('/#/tagebuch');
  await page.waitForFunction(() => navigator.serviceWorker.controller);
  await page.reload();
  const cached = () => page.evaluate(async () => (await (await caches.open('kit-data')).keys()).map((r) => new URL(r.url).pathname));
  await expect.poll(cached).toContain('/api/diary');
  await page.evaluate(async () => (await caches.open('kit-data')).put('/__kit_owner', new Response('999')));
  await page.evaluate(() => fetch('/api/gibt-es-nicht'));
  await expect.poll(cached).toEqual(['/__kit_owner']);
});

const VIEWS = ['#/', '#/?status=watchlist', '#/?status=gesehen&wieder=1', '#/tagebuch', '#/titel/film/949', '#/titel/serie/1396', '#/titel/film/1', '#/person/1158', '#/suche', '#/entdecken', '#/heute', '#/suche?q=serienfilm', '#/mehr', '#/freunde', '#/gruppen', '#/entscheidungen', '#/settings', '#/settings/konto', '#/settings/darstellung', '#/settings/werkzeuge?sec=sec-import', '#/settings/werkzeuge?sec=sec-letterboxd', '#/settings/dienste', '#/settings/hilfe', '#/settings/verwaltung', '#/starts', '#/teilen', '#/teilen?was=jahr/2026', '#/jahr', '#/neu', '#/statistik', '#/statistik?jahr=2026&art=film', '#/bewertungen', '#/rueckblick', '#/top', '#/tierlist', '#/tierlist?jahr=alle', '#/aufraeumen', '#/nachtragen', '#/nachtragen?jahr=2024&art=serie', '#/nachtragen?so=wischen&jahr=-2026', '#/bewertungen?art=serie', '#/gibt-es-nicht'];
designTests(test, expect, [...VIEWS, 'ext/impressum', 'ext/datenschutz'], { prepare: fakePosters });
// Der Fuß steht auch da, wenn der Link abgelaufen ist.
legalTests(test, expect, { views: VIEWS, guests: ['ext/film/abgelaufen'], prepare: fakePosters });

test.describe('Bunt', () => {
  designTests(test, expect, VIEWS, { prepare: async (page) => {
    await fakePosters(page);
    await page.addInitScript(() => { localStorage.setItem('mh_bunt', '1'); });
  } });
});

test('Skripte und Styles tragen die Version, damit kein Proxy alte zur neuen Seite liefert', async ({ page }) => {
  const plain = [];
  page.on('request', (r) => { if (/\.(js|css)$/.test(new URL(r.url()).pathname) && !/\?v=[0-9a-f]{16}$/.test(r.url())) plain.push(r.url()); });
  await page.goto('/');
  await expect(page.locator('#main h1')).toHaveCount(1);
  await page.evaluate(() => navigator.serviceWorker.ready);
  expect(plain).toEqual([]);
});

startTests(test, expect, {
  ready: (page) => page.locator('#view-root .wall-bar'),
  // Der erste Start ist etwas weiter als im Kit: Stand vom 30.12.2026 waren 82 Anfragen.
  limits: { first: { requests: 100 } },
});
