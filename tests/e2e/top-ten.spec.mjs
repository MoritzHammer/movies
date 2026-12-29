import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';

import { NO_WORKER, clear, fakePosters, log } from './helpers.mjs';

const TEN = [949, 603, 348, 78, 335984, 582, 832, 19, 129, 976893];
const choose = (request, path, tmdb_ids) => request.put(`/api/top-ten/${path}`, { data: { tmdb_ids } });
const mine = (page) => page.getByRole('region', { name: 'Deine Top 10' });
const rest = (page) => page.getByRole('region', { name: 'Zur Auswahl' }).getByRole('button');
const names = (page) => mine(page).locator('a .visually-hidden').allTextContents();
const undo = (page, text) => page.locator('.toast', { hasText: text }).getByRole('button', { name: 'Rückgängig' });

test.beforeEach(async ({ page, request }) => { await fakePosters(page); await clear(request); });
test.afterAll(({ request }) => clear(request));

test('Top 10 wählen, ordnen, entfernen, zurückholen und Jahr wechseln', async ({ page, request }) => {
  await page.goto('/#/top');
  await expect(page.getByText('Noch nichts zu wählen')).toBeVisible();
  await log(request, { tmdb_id: 603, rating: 6 });
  await log(request, { tmdb_id: 949, rating: 9 });
  await log(request, { tmdb_id: 949, rating: 7, watched_on: '2026-02-02' });
  await log(request, { tmdb_id: 78, watched_on: '2025-02-02' });
  await log(request, { kind: 'serie', tmdb_id: 1396, season: 2, rating: 8 });
  await log(request, { kind: 'serie', tmdb_id: 1396, season: 1 });
  await page.goto('/#/statistik');
  await page.getByLabel('Jahr', { exact: true }).selectOption('2026');
  await page.getByRole('link', { name: 'Top 10 wählen' }).click();

  // Nur Filme aus 2026, jeder einmal, die besten zuerst.
  await expect(rest(page)).toHaveCount(2);
  await expect(rest(page).first()).toHaveAccessibleName('Heat auf Platz 1');
  // Zwei schnelle Tipps hintereinander zählen beide.
  await rest(page).last().click();
  await rest(page).first().click();
  await expect.poll(() => names(page)).toEqual(['Platz 1: Matrix', 'Platz 2: Heat']);
  await expect(page.getByText('Alles Gesehene ist dabei, 2 Titel.')).toBeVisible();

  await page.getByRole('button', { name: 'Top 10 ändern' }).click();
  await page.getByLabel('Platz von Heat').selectOption('1');
  await expect.poll(() => names(page)).toEqual(['Platz 1: Heat', 'Platz 2: Matrix']);
  await expect(page.getByLabel('Platz von Heat')).toBeFocused();
  await page.getByRole('button', { name: 'Heat entfernen' }).click();
  await expect.poll(() => names(page)).toEqual(['Platz 1: Matrix']);
  await undo(page, 'entfernt').click();
  await expect.poll(() => names(page)).toEqual(['Platz 1: Heat', 'Platz 2: Matrix']);
  await page.keyboard.press('Escape');

  await page.getByRole('button', { name: 'Serien', exact: true }).click();
  await expect(rest(page)).toHaveCount(1);
  await rest(page).click();
  await expect.poll(() => names(page)).toEqual(['Platz 1: Breaking Bad']);
  await undo(page, 'Breaking Bad').click();
  await expect(rest(page)).toHaveCount(1);
  await page.getByLabel('Jahr', { exact: true }).selectOption('2025');
  await expect(page.getByText('2025 stehen keine Serien im Tagebuch.')).toBeVisible();
  await page.getByRole('button', { name: 'Filme', exact: true }).click();
  await expect(rest(page)).toHaveAccessibleName('Blade Runner auf Platz 1');

  await page.goto('/#/top?jahr=2026');
  await page.reload();
  await expect.poll(() => names(page)).toEqual(['Platz 1: Heat', 'Platz 2: Matrix']);
  await mine(page).getByRole('link', { name: 'Heat' }).click();
  await expect(page.getByRole('heading', { name: 'Heat', level: 1 })).toBeVisible();
});

test.describe(() => {
  test.use(NO_WORKER);
  test('Schlägt das Speichern fehl, bleibt die alte Auswahl', async ({ page, request }) => {
    await log(request, { tmdb_id: 949 });
    await log(request, { tmdb_id: 603 });
    await choose(request, '2026/film', [949]);
    await page.route('**/api/top-ten/2026/film', (r) => r.fulfill({ status: 500, contentType: 'application/json', body: '{"message":"Kaputt."}' }));
    await page.goto('/#/top?jahr=2026');
    await rest(page).click();
    await expect(page.locator('.toast--error')).toContainText('Kaputt.');
    await expect.poll(() => names(page)).toEqual(['Platz 1: Heat']);
    await expect(rest(page)).toHaveCount(1);
  });
});

test('Volle Liste: Bild teilen und Designregeln', async ({ page, request }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  for (const [i, tmdb_id] of [...TEN, 1].entries()) await log(request, { tmdb_id, rating: (i % 10) + 1 });
  expect((await choose(request, '2026/film', TEN)).status()).toBe(204);
  for (const [width, height] of [[320, 640], [390, 844], [1440, 900]]) {
    await page.setViewportSize({ width, height });
    await page.goto('/#/top?jahr=2026');
    await page.reload();
    await expect(page.getByText('Alle zehn Plätze sind vergeben.')).toBeVisible();
    await expect(rest(page)).toBeDisabled();
    expect(await designProblems(page), `bei ${width}`).toEqual([]);
    await page.getByRole('button', { name: 'Top 10 ändern' }).click();
    expect(await designProblems(page), `ändern bei ${width}`).toEqual([]);
    await page.keyboard.press('Escape');
    await page.getByRole('button', { name: 'Top 10 teilen' }).click();
    await expect(page.getByRole('img', { name: /^Meine Top 10 Filme 2026: Heat, Matrix, / })).toBeVisible();
    expect(await designProblems(page), `teilen bei ${width}`).toEqual([]);
    if (width === 1440) {
      // Die Plakate sind blau und kommen wirklich im Bild an, auf Platz 1 wie auf Platz 10.
      for (const at of [[300, 700], [920, 1200]]) {
        const [r, , b] = await page.locator('canvas').evaluate((el, [x, y]) => [...el.getContext('2d').getImageData(x, y, 1, 1).data], at);
        expect(b - r, `Plakat bei ${at}`).toBeGreaterThan(80);
      }
      const download = page.waitForEvent('download');
      await page.getByRole('button', { name: 'Bild speichern' }).click();
      expect((await download).suggestedFilename()).toBe('top-10-filme-2026.jpg');
    }
    await page.keyboard.press('Escape');
  }
});
