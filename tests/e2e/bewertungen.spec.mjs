import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';
import { clear, fakePosters, row } from './helpers.mjs';

test.beforeEach(async ({ page, request }) => { await fakePosters(page); await clear(request); });

const line = (page) => page.locator('[data-ratings]');

test('Titelseite zeigt TMDB, IMDb und Rotten Tomatoes, Fehlendes fehlt einfach', async ({ page }) => {
  await page.goto('/#/titel/film/949');
  await expect(line(page).locator('span')).toHaveText(['TMDB 7,9', 'IMDb 8,3', 'Rotten Tomatoes 84 %']);
  await page.goto('/#/titel/serie/1396');
  await expect(line(page).locator('span')).toHaveText(['TMDB 8,9', 'IMDb 9,5']);
  // Bei OMDb unbekannt.
  await page.goto('/#/titel/film/603');
  await expect(line(page).locator('span')).toHaveText(['TMDB 7,9']);
});

test.describe('Ohne Service Worker', () => {
  // Er holt die Daten sonst an page.route vorbei.
  test.use({ serviceWorkers: 'block' });

  test('Eigene Sterne laden die Bewertungen nicht neu', async ({ page }) => {
    let calls = 0;
    await page.route('**/ratings', (r) => { calls += 1; return r.continue(); });
    await page.goto('/#/titel/film/949');
    await expect(line(page)).toContainText('IMDb 8,3');
    await page.locator('[data-mine] [data-star="5"]').click();
    await expect(row(page)).toHaveCount(1);
    await expect(line(page)).toContainText('IMDb 8,3');
    expect(calls).toBe(1);
  });

  test('Fällt OMDb aus, bleibt die Seite nutzbar. Ein falscher Schlüssel wird genannt', async ({ page }) => {
    await page.route('**/ratings', (r) => r.fulfill({ status: 500, contentType: 'application/json', body: '{"message":"Kaputt."}' }));
    await page.goto('/#/titel/film/949');
    await expect(line(page).locator('span')).toHaveText(['TMDB 7,9']);
    await expect(page.getByRole('button', { name: 'Gesehen', exact: true })).toBeEnabled();
    await expect(page.locator('.toast')).toHaveCount(0);

    await page.setViewportSize({ width: 320, height: 640 });
    await page.route('**/ratings', (r) => r.fulfill({ json: { imdb: null, rotten_tomatoes: null, hint: 'OMDb lehnt den Schlüssel ab. Bitte OMDB_API_KEY in der .env prüfen.' } }));
    await page.reload();
    await expect(line(page)).toContainText('OMDB_API_KEY');
    expect(await designProblems(page)).toEqual([]);
  });
});
