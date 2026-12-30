import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';
import { card, clear, fakePosters, log, pick, row } from './helpers.mjs';

test.beforeEach(async ({ page, request }) => { await fakePosters(page); await clear(request); });

const list = (request, data) => request.post('/api/watchlist', { data: { kind: 'film', ...data } });
const BREAKING = { kind: 'serie', tmdb_id: 1396 };
const tab = (page, name) => page.getByRole('group', { name: 'Auswahl' }).getByRole('button', { name, exact: true });
const status = (page, name) => page.getByRole('group', { name: 'Status' }).getByRole('button', { name, exact: true });
const names = (page) => page.locator('.wall a > .visually-hidden').allTextContents().then((all) => all.map((t) => t.slice(0, 4)));

/** Gefüllte Sterne auf der Seite, halbe zählen halb. */
const stars = (scope) => scope.locator('[data-star]').evaluateAll((all) => all.reduce((n, s) => n + { full: 1, half: 0.5, none: 0 }[s.dataset.fill], 0));

test('Jeder Titel steht einmal da, die Auswahl bleibt beim Zurückgehen', async ({ page, request }) => {
  await page.goto('/');
  await expect(page.getByText('Noch nichts in der Sammlung')).toBeVisible();
  await log(request, { tmdb_id: 949, rating: 9 });
  await log(request, { tmdb_id: 949, rating: 6, watched_on: '2020-01-02' });
  await log(request, { tmdb_id: 603, watched_on: '2025-01-02' });
  await log(request, { ...BREAKING, season: 1, rating: 8 });
  await list(request, { ...BREAKING, started: true });
  await list(request, { tmdb_id: 78 });
  await page.reload();
  await expect(card(page)).toHaveCount(4);
  await expect(card(page, 'Heat')).toContainText('4,5 ★');
  await expect(card(page, 'Breaking Bad')).toContainText('Staffel 2');
  await expect(card(page, 'Matrix')).toContainText('Gesehen');
  await expect(card(page, 'Blade Runner')).toContainText('Watchlist');

  await tab(page, 'Läuft').click();
  await expect(tab(page, 'Läuft')).toBeFocused();
  await expect.poll(() => names(page)).toEqual(['Brea']);
  await tab(page, 'Gesehen').click();
  await expect(card(page)).toHaveCount(3);
  await tab(page, 'Watchlist').click();
  await expect.poll(() => names(page)).toEqual(['Blad']);
  await card(page, 'Blade Runner').click();
  await expect(page.getByRole('heading', { name: 'Blade Runner', level: 1 })).toBeVisible();
  await page.goBack();
  await expect(tab(page, 'Watchlist')).toHaveAttribute('aria-pressed', 'true');
  await expect(card(page)).toHaveCount(1);
  // Lesezeichen aus 0.1.0.
  await page.goto('/#/watchlist');
  await expect(tab(page, 'Watchlist')).toHaveAttribute('aria-pressed', 'true');
});

test('Sortieren und filtern, die Sortierung bleibt nach dem Neuladen', async ({ page, request }) => {
  for (const tmdb_id of [949, 1, 78]) await list(request, { tmdb_id });
  await list(request, BREAKING);
  await log(request, { tmdb_id: 603, rating: 10, watched_on: '2020-01-02' });
  await page.goto('/');
  const button = page.getByRole('button', { name: /^Sortieren und filtern/ });
  const choose = async (label, option) => {
    await button.click();
    await page.getByRole('combobox', { name: label }).selectOption(option);
    await page.getByRole('button', { name: 'Anzeigen' }).click();
  };
  await choose('Sortieren', 'Kürzeste zuerst');
  await expect.poll(() => names(page)).toEqual(['Brea', 'Blad', 'Matr', 'Heat', '<img']);
  await page.reload();
  await expect.poll(() => names(page)).toEqual(['Brea', 'Blad', 'Matr', 'Heat', '<img']);
  await choose('Sortieren', 'Deine besten zuerst');
  await expect.poll(async () => (await names(page))[0]).toBe('Matr');
  await choose('Film oder Serie', 'Serien');
  await expect.poll(() => names(page)).toEqual(['Brea']);
  await expect(page.getByRole('button', { name: 'Sortieren und filtern, 1 aktiv' })).toBeFocused();
  await choose('Sterne', '5 Sterne');
  await page.getByRole('button', { name: 'Filter zurücksetzen' }).click();
  await expect(card(page)).toHaveCount(5);
});

test('Zufallstipp zieht nie zweimal denselben und führt zur Seite', async ({ page, request }) => {
  await list(request, { tmdb_id: 949 });
  await page.goto('/#/?status=watchlist');
  await expect(card(page)).toHaveCount(1);
  await expect(page.getByRole('button', { name: 'Zufallstipp' })).toHaveCount(0);
  await list(request, { tmdb_id: 603 });
  await page.reload();
  await page.setViewportSize({ width: 320, height: 640 });
  await page.getByRole('button', { name: 'Zufallstipp' }).click();
  const title = page.getByRole('dialog').locator('.serif-heading');
  expect(await designProblems(page)).toEqual([]);
  for (let i = 0; i < 4; i++) {
    const before = await title.textContent();
    await page.getByRole('button', { name: 'Noch einmal' }).click();
    await expect(title).toHaveText(before === 'Heat' ? 'Matrix' : 'Heat');
  }
  const last = await title.textContent();
  await page.getByRole('link', { name: 'Ansehen' }).click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(page.getByRole('heading', { name: last, level: 1 })).toBeVisible();
});

test('Volle Sammlung hält die Designregeln ein', async ({ page, request }) => {
  for (let i = 0; i < 25; i++) await log(request, { tmdb_id: 1000 + i, rating: (i % 10) + 1 });
  await list(request, { tmdb_id: 1 });
  await list(request, { ...BREAKING, started: true });
  await page.goto('/');
  await expect(card(page)).toHaveCount(27);
  for (const [width, height] of [[320, 640], [390, 844], [800, 1100], [1440, 900]]) {
    await page.setViewportSize({ width, height });
    expect(await designProblems(page)).toEqual([]);
  }
});

test('Mit der Maus auf dem Plakat bewerten und Status ändern', async ({ page, request }) => {
  await list(request, { tmdb_id: 949 });
  await list(request, { tmdb_id: 603 });
  await page.goto('/');
  const heat = page.locator('.wall > li').filter({ hasText: 'Heat' });
  await heat.hover();
  const over = heat.locator('.wall-over');
  await expect(over).toContainText('1995 · 170 Min.');
  // Die Sterne sind schmaler als 44 px, weil es sie nur mit der Maus gibt.
  expect((await designProblems(page)).filter((p) => !/^Zu klein.*Sterne? geben/.test(p))).toEqual([]);
  // Zwei schnelle Klicks geben einen halben Stern weniger und legen nur einen Eintrag an.
  await over.locator('[data-star="4"]').click();
  await over.locator('[data-star="4"]').click();
  await expect.poll(async () => (await (await request.get('/api/diary')).json()).map((e) => e.rating)).toEqual([7]);
  await expect(over.locator('[data-status="gesehen"]')).toHaveAttribute('aria-pressed', 'true');
  await page.mouse.move(0, 0);
  await expect(over).toHaveCount(0);
  await expect(card(page, 'Heat')).toContainText('3,5 ★');

  const matrix = page.locator('.wall > li').filter({ hasText: 'Matrix' });
  await matrix.locator('.poster').hover();
  await matrix.locator('[data-status="watchlist"]').click();
  await expect(matrix.locator('[data-status="watchlist"]')).toHaveAttribute('aria-pressed', 'false');
  await page.mouse.move(0, 0);
  await expect(card(page)).toHaveCount(1);
  await page.getByRole('button', { name: 'Rückgängig' }).last().click();
  await expect(card(page)).toHaveCount(2);
  await heat.locator('.poster').click({ position: { x: 20, y: 90 } });
  await expect(page.getByRole('heading', { name: 'Heat', level: 1 })).toBeVisible();
});

test('Titelseite: Sterne tippen trägt ein, Rückgängig stellt die Watchlist wieder her', async ({ page, request }) => {
  await list(request, { tmdb_id: 949 });
  await page.goto('/#/titel/film/949');
  const mine = page.locator('[data-mine]');
  await expect(page.getByText('Ein Kommissar jagt').first()).toBeVisible();
  await expect(page.getByRole('link', { name: 'Trailer' })).toHaveAttribute('href', 'https://www.youtube.com/watch?v=trailer-949');
  await expect(status(page, 'Watchlist')).toHaveAttribute('aria-pressed', 'true');
  await expect(status(page, 'Schaue ich')).toHaveAttribute('aria-pressed', 'false');

  await mine.locator('[data-star="5"]').click();
  await expect(status(page, 'Gesehen')).toHaveAttribute('aria-pressed', 'true');
  await expect(mine.locator('[data-star="5"]')).toBeFocused();
  await expect(row(page)).toHaveCount(1);
  await expect(row(page)).toContainText('5 ★');
  await page.getByRole('button', { name: 'Rückgängig' }).click();
  await expect(status(page, 'Watchlist')).toHaveAttribute('aria-pressed', 'true');
  await expect(row(page)).toHaveCount(0);
  expect(await stars(mine)).toBe(0);
});

test('Titelseite: Sterne ändern die neueste Sichtung, nicht die alte', async ({ page, request }) => {
  await log(request, { tmdb_id: 949, rating: 6, watched_on: '2020-01-02', note: 'alt' });
  await log(request, { tmdb_id: 949, watched_on: '2026-01-02' });
  await page.goto('/#/titel/film/949');
  const mine = page.locator('[data-mine]');
  await expect.poll(() => stars(mine)).toBe(3);
  await mine.locator('[data-star="5"]').click();
  await expect(row(page).first()).toContainText('5 ★');
  await expect(row(page).last()).toContainText('3 ★');
  const [entry] = await (await request.get('/api/diary')).json();
  expect(entry).toMatchObject({ rating: 10, watched_on: '2026-01-02' });
});

test('Titelseite: Szenenbild als Banner, ohne geht es auch', async ({ page }) => {
  const banner = page.locator('.title-banner');
  for (const [width, height] of [[320, 640], [390, 844], [700, 900], [1440, 900]]) {
    await page.setViewportSize({ width, height });
    await page.goto('/#/titel/film/949');
    await expect(banner).toBeVisible();
    // Sterne und Status sind auch mit Banner ohne Scrollen da.
    await expect(page.locator('[data-mine] .states')).toBeInViewport({ ratio: 1 });
    expect(await designProblems(page)).toEqual([]);
    await page.goto('/#/titel/film/1');
    await expect(page.locator('.title-page')).toBeVisible();
    await expect(banner).toHaveCount(0);
  }
});

test('Titelseite: Lädt das Szenenbild nicht, verschwindet das Banner', async ({ page }) => {
  await page.route('https://image.tmdb.org/t/p/w1280/**', (r) => r.abort());
  await page.goto('/#/titel/film/949');
  await expect(page.getByRole('heading', { name: 'Heat', level: 1 })).toBeVisible();
  await expect(page.locator('.title-banner')).toHaveCount(0);
});

test.describe('Ohne Service Worker', () => {
  // Er holt die Daten sonst an page.route vorbei.
  test.use({ serviceWorkers: 'block' });

  test('Eingetragenes bleibt in der Sammlung, Fehler beim Bewerten werden gemeldet', async ({ page }) => {
    await page.goto('/');
    await (await pick(page, 'heat')).getByRole('button', { name: 'Speichern', exact: true }).click();
    await expect(card(page, 'Heat')).toBeVisible();
    await card(page, 'Heat').click();
    await page.route('**/api/diary/*', (r) => r.fulfill({ status: 500, contentType: 'application/json', body: '{"message":"Kaputt."}' }));
    await page.locator('[data-mine] [data-star="5"]').click();
    await expect(page.locator('.toast--error')).toContainText('Kaputt.');
    await expect.poll(() => stars(page.locator('[data-mine]'))).toBe(0);
  });
});

test('Im Browser-Tab steht auf jeder Seite nur „Movies“', async ({ page, request }) => {
  await log(request, { tmdb_id: 949 });
  for (const path of ['', 'tagebuch', 'watchlist', 'suche', 'neu', 'statistik', 'bewertungen', 'import', 'mehr', 'titel/film/949']) {
    await page.goto(`/#/${path}`);
    await expect(page.locator('#main h1')).toHaveCount(1);
    await expect(page).toHaveTitle('Movies');
  }
});

test('Von einem Titel aus bleibt markiert, woher man kam', async ({ page, request }) => {
  await log(request, { tmdb_id: 949, rating: 8 });
  await page.setViewportSize({ width: 390, height: 844 });
  const marked = page.locator('.bottom-nav a[aria-current="page"]');
  await page.goto('/#/tagebuch');
  await page.locator('a[href="#/titel/film/949"], .list-row').first().waitFor();
  await page.evaluate(() => { location.hash = '#/titel/film/949'; });
  await expect(page.getByRole('heading', { level: 1, name: 'Heat' })).toBeVisible();
  await expect(marked).toHaveText('Tagebuch');
  await page.reload();
  await expect(marked).toHaveText('Sammlung');
});

test('Am Rechner sucht man direkt in der Kopfzeile, zuletzt Geöffnetes steht in der Suche', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('searchbox', { name: 'Film oder Serie suchen' }).fill('matrix');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/#\/suche\?q=matrix$/);
  await row(page).filter({ hasText: 'Matrix' }).first().click();
  await expect(page.getByRole('heading', { level: 1, name: 'Matrix' })).toBeVisible();
  await page.goto('/#/suche');
  await expect(page.getByText('Zuletzt geöffnet')).toBeVisible();
  await expect(row(page)).toHaveCount(1);
  expect(await designProblems(page)).toEqual([]);
});
