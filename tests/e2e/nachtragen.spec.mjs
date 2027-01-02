import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';
import { clear, fakePosters, log, pick, row } from './helpers.mjs';

test.use({ viewport: { width: 390, height: 844 } });
test.beforeEach(async ({ page, request }) => { await fakePosters(page); await clear(request); });

const film = (page, name) => page.getByRole('button', { name, exact: true });
const diary = async (request) => (await (await request.get('/api/diary')).json()).map((e) => [e.title, e.watched_on, e.rating]);

test('Nachtragen: Jahr wählen, antippen, Sterne, zurücknehmen, Suche', async ({ page, request }) => {
  await log(request, { tmdb_id: 603 });
  await request.post('/api/watchlist', { data: { kind: 'film', tmdb_id: 78 } });
  await page.goto('/#/settings/werkzeuge');
  await page.getByRole('link', { name: 'Nachtragen öffnen' }).click();
  await expect(page.locator('#back a')).toHaveText('← Einstellungen');
  await expect(film(page, 'Heat')).toBeVisible();
  // Was schon im Tagebuch steht, fehlt in der Auswahl.
  await expect(film(page, 'Matrix')).toHaveCount(0);

  await film(page, 'Blade Runner').click();
  await page.getByLabel('Wann gesehen?').selectOption('2024');
  await film(page, 'Heat').click();
  await expect(film(page, 'Heat')).toHaveAttribute('aria-pressed', 'true');
  await expect(film(page, 'Heat')).toContainText('2024');
  await expect(page.locator('[data-count]')).toHaveText('2 Titel eingetragen');
  await page.locator('.catchup-last [data-star="4"]').click();
  await expect.poll(() => diary(request)).toEqual([['Matrix', '2026-01-02', null], ['Heat', '2024', 8], ['Blade Runner', '', null]]);
  for (const [width, height] of [[320, 640], [820, 1180], [1440, 900]]) {
    await page.setViewportSize({ width, height });
    expect(await designProblems(page)).toEqual([]);
  }

  // Noch einmal tippen nimmt es zurück, auch von der Watchlist.
  await film(page, 'Blade Runner').click();
  await expect.poll(async () => (await diary(request)).length).toBe(2);
  await expect.poll(async () => (await (await request.get('/api/watchlist')).json()).map((w) => w.title)).toEqual(['Blade Runner']);

  await page.getByLabel('Titel suchen').fill('dark');
  await film(page, 'Dark, Serie').click();
  await expect.poll(() => diary(request)).toContainEqual(['Dark', '2024', null]);
  await page.getByLabel('Titel suchen').fill('matrix');
  await expect(page.getByRole('link', { name: 'Matrix, schon im Tagebuch' })).toBeVisible();
  await page.reload();
  await expect(page.getByLabel('Wann gesehen?')).toHaveValue('2024');
  await expect(film(page, 'Blade Runner')).toBeVisible();
  await expect(film(page, 'Heat')).toHaveCount(0);
});

test('Ohne genauen Tag: eintragen, Tagebuch, Filter, Statistik und später ergänzen', async ({ page, request }) => {
  await log(request, { tmdb_id: 949, watched_on: '2024', rating: 9 });
  await log(request, { tmdb_id: 603, watched_on: '2024-03-02' });
  await page.goto('/#/tagebuch');
  const dialog = await pick(page, 'blade runner');
  await dialog.getByRole('button', { name: 'Weiß nicht' }).click();
  await expect(dialog.getByLabel('Gesehen am')).toBeHidden();
  await dialog.getByRole('button', { name: 'Speichern', exact: true }).click();
  await expect(page.locator('#main h2')).toHaveText(['März 2024', '2024, ohne Tag', 'Ohne Datum']);
  for (const [width, height] of [[320, 640], [1440, 900]]) {
    await page.setViewportSize({ width, height });
    expect(await designProblems(page)).toEqual([]);
  }
  await page.goto('/#/tagebuch?jahr=ohne');
  await expect(row(page)).toHaveCount(1);
  await expect(page.getByRole('link', { name: 'Regale teilen' })).toBeVisible();

  await page.goto('/#/statistik');
  await expect(page.locator('.kpi--red .big-number')).toHaveText('3');
  await expect(page.locator('.kpi--blue .big-number')).toHaveText('1');
  await expect(page.locator('[data-year] option')).toHaveText(['Alle Jahre', '2024']);
  await expect(page.locator('#main')).not.toContainText(/Invalid|NaN/);

  await page.goto('/#/titel/film/949');
  await expect(row(page).first()).toContainText('2024');
  await row(page).first().click();
  const edit = page.getByRole('dialog', { name: 'Eintrag bearbeiten' });
  await expect(edit.getByLabel('Ungefähr gesehen')).toHaveValue('2024');
  await edit.getByLabel('Ungefähr gesehen').selectOption('2023');
  await edit.getByRole('button', { name: 'Speichern', exact: true }).click();
  await expect(row(page).first()).toContainText('2023');
  await row(page).first().click();
  await edit.getByRole('button', { name: 'Tag', exact: true }).click();
  await edit.getByLabel('Gesehen am').fill('2023-05-04');
  await edit.getByRole('button', { name: 'Speichern', exact: true }).click();
  await expect(row(page).first()).toContainText('4. Mai 2023');

  for (const path of ['#/titel/film/78', '#/aufraeumen', '#/rueckblick', '#/']) {
    await page.goto(`/${path}`);
    await expect(page.locator('#main')).not.toContainText(/Invalid|NaN/);
  }
  await page.goto('/#/aufraeumen');
  await page.getByRole('button', { name: 'Überspringen' }).click();
  await expect(page.locator('#main')).toContainText('Gesehen, ohne Datum');
});

const title = (page) => page.locator('.swipe-card h2').textContent();
/** Die Reihenfolge ist zufällig: mit „Nein“ weiter, bis der gesuchte Titel oben liegt. */
async function upTo(page, name) {
  for (let i = 0; i < 40 && await title(page) !== name; i++) {
    const before = await title(page);
    await page.getByRole('button', { name: 'Nein' }).click();
    await expect(page.locator('.swipe-card h2')).not.toHaveText(before);
  }
  await expect(page.locator('.swipe-card h2')).toHaveText(name);
}
async function swipe(page, by) {
  const box = await page.locator('.swipe-card').boundingBox();
  const [x, y] = [box.x + box.width / 2, box.y + 40];
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + by, y, { steps: 4 });
  await page.mouse.up();
}
const watchlist = async (request) => (await (await request.get('/api/watchlist')).json()).map((w) => w.title);
const forget = (request) => Promise.all(['film', 'serie'].map((kind) => request.delete(`/api/catchup/not-seen?kind=${kind}`)));

test('Wischen: vor einem Jahr, Sterne, Nein auf die Watchlist, zurück', async ({ page, request }) => {
  await forget(request);
  await log(request, { tmdb_id: 603 });
  await page.goto('/#/nachtragen');
  await page.getByRole('button', { name: 'Wischen' }).click();
  await page.getByLabel('Wann gesehen?').selectOption({ label: 'Vor 2026' });
  for (const [width, height] of [[320, 640], [820, 1180], [1440, 900], [390, 844]]) {
    await page.setViewportSize({ width, height });
    expect(await designProblems(page)).toEqual([]);
  }
  const first = await title(page);
  await swipe(page, 150);
  await expect.poll(() => diary(request)).toEqual([['Matrix', '2026-01-02', null], [first, '-2026', null]]);
  await expect(page.locator('.swipe-card h2')).not.toHaveText(first);
  const second = await title(page);
  await page.locator('.swipe-stars [data-star="4"]').click();
  await expect.poll(() => diary(request)).toContainEqual([second, '-2026', 8]);
  await expect(page.locator('[data-count]')).toHaveText('2 Titel eingetragen');

  // Ohne Haken bleibt „Nein“ nur hier gemerkt, mit Haken steht der Titel auf der Watchlist.
  await expect(page.locator('.swipe-card h2')).not.toHaveText(second);
  const third = await title(page);
  await swipe(page, -150);
  await expect(page.locator('.swipe-card h2')).not.toHaveText(third);
  await page.getByText('Gesehen vor 2026', { exact: true }).click();
  await page.getByLabel('Nicht Gesehenes auf die Watchlist').check();
  const fourth = await title(page);
  await page.getByRole('button', { name: 'Nein' }).click();
  await expect.poll(() => watchlist(request)).toEqual([fourth]);
  await expect(page.locator('.swipe-card h2')).not.toHaveText(fourth);
  const back = page.getByRole('button', { name: 'Einen zurück' });
  for (const name of [fourth, third, second]) {
    await back.click();
    await expect(page.locator('.swipe-card h2')).toHaveText(name);
  }
  await expect.poll(() => watchlist(request)).toEqual([]);
  await expect.poll(async () => (await diary(request)).length).toBe(2);
  await page.getByRole('button', { name: 'Nein' }).click();
  await expect(page.locator('.swipe-card h2')).not.toHaveText(second);
  await expect.poll(() => watchlist(request)).toEqual([second]);

  // Nach dem Neuladen ist alles noch eingestellt, und Beantwortetes kommt nicht wieder.
  await page.reload();
  await page.getByText('Gesehen vor 2026, sonst Watchlist').click();
  await expect(page.getByLabel('Wann gesehen?')).toHaveValue('-2026');
  await expect(page.getByLabel('Nicht Gesehenes auf die Watchlist')).toBeChecked();
  await page.getByLabel('Nicht Gesehenes auf die Watchlist').uncheck();
  const seen = new Set();
  while (await page.locator('.swipe-card').count()) {
    const name = await title(page);
    seen.add(name);
    await page.keyboard.press('Tab');
    await page.locator('[data-vote="no"]').click();
    await expect(page.locator('.swipe-card h2').filter({ hasText: new RegExp(`^${name}$`) })).toHaveCount(0);
  }
  expect([first, second, 'Matrix'].filter((name) => seen.has(name))).toEqual([]);
  expect(seen.has(third)).toBe(true);
  await expect(page.getByText('Alles durch')).toBeVisible();
  expect(await designProblems(page)).toEqual([]);
  await page.getByRole('button', { name: /noch einmal zeigen/ }).click();
  await expect(page.locator('.swipe-card')).toBeVisible();

  await page.goto('/#/tagebuch?jahr=ohne');
  await expect(page.locator('#main h2')).toHaveText(['Vor 2026']);
  await row(page).first().click();
  await expect(row(page).first()).toContainText('Vor 2026');
  await row(page).first().click();
  await expect(page.getByLabel('Ungefähr gesehen')).toHaveValue('-2026');
  await page.keyboard.press('Escape');
  for (const path of ['#/statistik', '#/rueckblick', '#/', '#/aufraeumen', '#/bewertungen']) {
    await page.goto(`/${path}`);
    await expect(page.locator('#main h1').first()).toBeVisible();
    await expect(page.locator('#main')).not.toContainText(/Invalid|NaN|-202/);
  }
});

test('Wischen bei Serien fragt nach der Staffel', async ({ page, request }) => {
  await forget(request);
  await page.goto('/#/nachtragen?so=wischen&art=serie');
  await upTo(page, 'Breaking Bad');
  const dialog = page.getByRole('dialog', { name: 'Breaking Bad' });
  await swipe(page, 150);
  await expect(dialog.getByLabel('Bis wohin gesehen?').locator('option')).toHaveText(['Ganze Serie', 'Bis Staffel 1', 'Bis Staffel 2', 'Bis Staffel 3', 'Bis Staffel 4']);
  // Die Karte gleitet erst zurück.
  await expect.poll(() => designProblems(page)).toEqual([]);
  // Schließen trägt nichts ein, die Karte bleibt.
  await page.keyboard.press('Escape');
  await expect(page.locator('.swipe-card h2')).toHaveText('Breaking Bad');
  await page.locator('.swipe-stars [data-star="5"]').click();
  await dialog.getByLabel('Bis wohin gesehen?').selectOption('3');
  await dialog.getByRole('button', { name: 'Eintragen' }).click();
  const seasons = async () => (await (await request.get('/api/diary')).json()).map((e) => [e.title, e.season, e.watched_on, e.rating]);
  await expect.poll(seasons).toEqual([['Breaking Bad', 3, '', 10], ['Breaking Bad', 2, '', null], ['Breaking Bad', 1, '', null]]);
  await expect(page.locator('.swipe-card h2')).not.toHaveText('Breaking Bad');
  await page.getByRole('button', { name: 'Einen zurück' }).click();
  await expect.poll(seasons).toEqual([]);
  await page.getByRole('button', { name: 'Gesehen', exact: true }).click();
  await dialog.getByRole('button', { name: 'Eintragen' }).click();
  await expect.poll(seasons).toEqual([['Breaking Bad', null, '', null]]);
});

test('Wischen: Geht das Speichern schief, kommt der Titel noch einmal', async ({ page, request }) => {
  await forget(request);
  await page.goto('/#/nachtragen?so=wischen');
  const first = await title(page);
  await page.route('**/api/diary', (route) => route.fulfill({ status: 502, json: { message: 'TMDB antwortet nicht.' } }));
  await page.getByRole('button', { name: 'Gesehen', exact: true }).click();
  await expect(page.getByText(`„${first}“: TMDB antwortet nicht.`)).toBeVisible();
  await expect(page.locator('[data-count]')).toHaveText('');
  await page.unroute('**/api/diary');
  await page.locator('[data-vote="no"]').click();
  await expect(page.locator('.swipe-card h2')).toHaveText(first);
});
