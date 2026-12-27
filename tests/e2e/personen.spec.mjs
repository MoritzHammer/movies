import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';
import { NO_WORKER, card, clear, fakePosters, log } from './helpers.mjs';

const shelf = (page, name) => page.locator('section').filter({ has: page.getByRole('heading', { name, exact: true }) });

test.beforeEach(async ({ page, request }) => { await fakePosters(page); await clear(request); });

test('Von der Filmseite zur Person und zu ihren anderen Titeln', async ({ page, request }) => {
  await log(request, { tmdb_id: 949, rating: 9 });
  await request.post('/api/watchlist', { data: { kind: 'film', tmdb_id: 78 } });
  await page.goto('/#/titel/film/949');
  const people = page.locator('.person');
  await expect(people).toHaveCount(6);
  await expect(people.first()).toContainText('Michael MannRegie');
  await expect(people.nth(1)).toContainText('Vincent Hanna');
  await page.getByRole('button', { name: 'Alle 15 anzeigen' }).click();
  await expect(people).toHaveCount(15);
  await expect(people.nth(6)).toBeFocused();
  await people.nth(1).click();
  await expect(page.getByRole('heading', { name: 'Al Pacino', level: 1 })).toBeVisible();
  await expect(page.getByText('1 Titel gesehen')).toBeVisible();
  await expect(shelf(page, 'Gesehen').locator('a')).toHaveCount(1);
  await expect(shelf(page, 'Auf deiner Watchlist').locator('a')).toHaveCount(1);
  await expect(card(page).first()).toContainText('4,5 ★');
  expect(await designProblems(page)).toEqual([]);
  await card(page).nth(1).click();
  await expect(page.getByRole('heading', { name: 'Blade Runner', level: 1 })).toBeVisible();

  await page.goto('/#/titel/serie/1396');
  await expect(page.locator('.person').first()).toContainText('Serienidee');
  await page.locator('.person').nth(1).click();
  await expect(page.getByText('Hier steht, was du mit Bryan Cranston gesehen oder vorgemerkt hast.')).toBeVisible();
});

test('Filme einer Person, die nirgends gespeichert sind', async ({ page, request }) => {
  await log(request, { tmdb_id: 949 });
  await page.goto('/#/person/1158');
  const unsaved = shelf(page, 'Noch nicht gespeichert').locator('.wall a');
  await expect(unsaved).toHaveCount(12);
  await expect(unsaved.first()).toContainText('Blade Runner');
  await expect(unsaved.filter({ hasText: 'Heat' })).toHaveCount(0);
  await page.getByRole('button', { name: 'Alle 27 anzeigen' }).click();
  await expect(unsaved).toHaveCount(27);
  await expect(unsaved.nth(12)).toBeFocused();
  expect(await designProblems(page)).toEqual([]);

  // Vorgemerkt rückt er nach oben, die Liste bleibt aufgeklappt.
  await unsaved.first().click({ button: 'right' });
  await page.getByRole('dialog').getByRole('button', { name: 'Watchlist' }).click();
  await page.keyboard.press('Escape');
  await expect(unsaved).toHaveCount(26);
  await expect(shelf(page, 'Auf deiner Watchlist').locator('a')).toContainText('Blade Runner');

  await page.goto('/#/person/638');
  await expect(card(page)).toHaveCount(2);
  await expect(shelf(page, 'Noch nicht gespeichert')).toHaveCount(0);

  // Ohne TMDB bleibt der Rest lesbar.
  await log(request, { kind: 'serie', tmdb_id: 1396 });
  await page.goto('/#/person/17419');
  await expect(shelf(page, 'Gesehen').locator('a')).toHaveCount(1);
  await expect(shelf(page, 'Noch nicht gespeichert')).toContainText('TMDB antwortet gerade nicht richtig');
});

test('Statistik nennt häufige Namen, Genres und Länder', async ({ page, request }) => {
  await log(request, { tmdb_id: 949, watched_on: '2025-03-01' });
  await log(request, { tmdb_id: 78, watched_on: '2026-01-02' });
  await log(request, { kind: 'serie', tmdb_id: 1396, season: 1, watched_on: '2026-02-02' });
  await page.goto('/#/statistik');
  const panel = (name) => page.locator('.panel').filter({ has: page.getByRole('heading', { name, exact: true }) });
  await expect(panel('Schauspieler')).toContainText('Al Pacino2');
  await expect(panel('Regie')).toContainText('Michael Mann2');
  await expect(panel('Genres')).toContainText('Krimi3');
  await expect(panel('Länder')).toContainText('Vereinigte Staaten3');
  await expect(panel('Länder')).toContainText('Hongkong');
  expect(await designProblems(page)).toEqual([]);
  await page.getByRole('button', { name: 'Serien', exact: true }).click();
  await expect(panel('Schauspieler')).toContainText('Noch niemand in mehr als einem Titel.');
  await expect(panel('Regie')).toHaveCount(0);
  await page.getByRole('button', { name: 'Alles', exact: true }).click();
  await panel('Regie').getByRole('link', { name: 'Michael Mann' }).click();
  await expect(card(page)).toHaveCount(2);
});

test.describe(() => {
  test.use(NO_WORKER);
  test('Fehlen die Angaben, bleiben Seite und Statistik lesbar', async ({ page, request }) => {
    await log(request, { tmdb_id: 603 });
    await page.goto('/#/titel/film/603');
    await expect(page.getByRole('heading', { name: 'Verlauf' })).toBeVisible();
    await expect(page.locator('.person')).toHaveCount(0);
    await page.route('**/api/stats/top', (r) => r.fulfill({ json: { cast: [], directors: [], genres: [], countries: [], missing: 1 } }));
    await page.goto('/#/statistik');
    await expect(page.getByText('Bei 1 Titel fehlen noch Angaben')).toBeVisible();
    await page.unroute('**/api/stats/top');
    await page.route('**/api/stats/top', (r) => r.fulfill({ status: 503, json: { error: 'weg' } }));
    await page.reload();
    await expect(page.getByRole('heading', { name: 'Dein Stand' })).toBeVisible();
    await expect(page.getByText('Was dir oft begegnet')).toHaveCount(0);
  });
});
