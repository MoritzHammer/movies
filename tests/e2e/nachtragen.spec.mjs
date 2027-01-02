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
  await page.getByLabel('Gesehen im Jahr').selectOption('2024');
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
  await expect(page.getByLabel('Gesehen im Jahr')).toHaveValue('2024');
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
  await expect(edit.getByLabel('Gesehen im Jahr')).toHaveValue('2024');
  await edit.getByLabel('Gesehen im Jahr').selectOption('2023');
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
