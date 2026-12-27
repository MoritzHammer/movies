import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';
import { NO_WORKER, card, clear, fakePosters, log, pick, row } from './helpers.mjs';

const JELLYFIN = `http://127.0.0.1:${process.env.TEST_JELLYFIN_PORT || '4192'}`;
const watched = (request, data = {}) => request.post(`${JELLYFIN}/watched`, { data });
const DARK = { kind: 'serie', tmdb_id: 70523 };

test.beforeEach(async ({ page, request }) => { await fakePosters(page); await clear(request); await watched(request); });
test.afterAll(async ({ request }) => { await watched(request); await request.delete('/api/jellyfin'); });

test('Jellyfin: Vorschlag bewerten, Rückgängig und ausblenden', async ({ page, request }) => {
  await request.post('/api/jellyfin', { data: { username: 'Local', password: 'geheim' } });
  await watched(request, {
    films: [{ tmdb: 949, day: '2026-03-07' }, { tmdb: 603, day: '2026-03-01' }],
    // Staffel 1 ganz, Staffel 2 halb gesehen.
    episodes: [{ show: 1396, season: 1, number: 1, day: '2026-02-01' }, { show: 1396, season: 1, number: 2, day: '2026-02-02' }, { show: 1396, season: 2, number: 1, day: '2026-02-03' }],
  });
  await page.goto('/');
  const hint = page.locator('.news-hint');
  await expect(hint).toContainText('Heat gesehen?');
  await expect(hint).toContainText('Am 7. März in Jellyfin · 2 weitere Hinweise');
  await hint.getByRole('link').click();
  await expect(row(page)).toHaveCount(3);
  await expect(row(page).nth(2)).toContainText('Staffel 1');
  expect(await designProblems(page)).toEqual([]);

  await row(page).nth(2).getByRole('button', { name: 'Breaking Bad' }).first().click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByLabel('Gesehen am')).toHaveValue('2026-02-02');
  await expect(dialog.getByLabel('Was hast du gesehen?')).toHaveValue('1');
  await dialog.locator('[data-star="5"]').click();
  await dialog.getByRole('button', { name: 'Speichern', exact: true }).click();
  await expect(row(page)).toHaveCount(2);
  await page.getByRole('button', { name: 'Rückgängig' }).click();
  await expect(row(page)).toHaveCount(3);

  await page.getByRole('button', { name: '„Heat“ ausblenden' }).click();
  await expect(row(page)).toHaveCount(2);
  await page.getByRole('button', { name: 'Rückgängig' }).click();
  await expect(row(page)).toHaveCount(3);
  await page.getByRole('button', { name: 'Alle ausblenden' }).click();
  await expect(page.getByText('Nichts Neues')).toBeVisible();
  await page.goto('/#/');
  await expect(page.getByText('Noch nichts in der Sammlung')).toBeVisible();
  await expect(hint).toHaveCount(0);

  // Noch einmal gesehen erscheint wieder.
  await watched(request, { films: [{ tmdb: 949, day: '2026-04-01' }] });
  await page.reload();
  await expect(hint).toContainText('Am 1. April in Jellyfin');
  await hint.getByRole('button', { name: 'Bewerten' }).click();
  await page.getByRole('dialog').locator('[data-star="4"]').click();
  await page.getByRole('button', { name: 'Speichern', exact: true }).click();
  await expect(card(page, 'Heat')).toContainText('4 ★');
  await expect(hint).toHaveCount(0);
});

test('Neue Staffel einer gesehenen Serie, Ausblenden gilt', async ({ page, request }) => {
  await log(request, { ...DARK, season: 1, watched_on: '2025-01-02' });
  await page.goto('/');
  await expect(page.locator('.news-hint')).toContainText('Neue Staffel: Dark');
  await page.locator('.news-hint').getByRole('link').click();
  await expect(row(page)).toContainText('Staffel 3, seit 1. Februar 2026');
  await page.getByRole('button', { name: '„Dark“ ausblenden' }).click();
  await expect(page.getByText('Nichts Neues')).toBeVisible();
  await page.getByRole('button', { name: 'Rückgängig' }).click();
  await expect(row(page)).toHaveCount(1);
  await row(page).getByRole('link').click();
  await expect(page.getByRole('heading', { name: 'Dark', level: 1 })).toBeVisible();
});

test.describe(() => {
  test.use(NO_WORKER);
  test('Klemmt Jellyfin, bleibt die Sammlung lesbar und die Seite nennt den Grund', async ({ page, request }) => {
    await log(request, { tmdb_id: 949 });
    await page.route('**/api/news', (r) => r.fulfill({ json: { invitations: [], seasons: [], seen: [], more: false, jellyfin: true, problem: 'Jellyfin ist gerade nicht erreichbar.' } }));
    await page.goto('/');
    await expect(card(page)).toHaveCount(1);
    await expect(page.locator('.news-hint')).toHaveCount(0);
    await page.goto('/#/neu');
    await expect(page.getByRole('alert')).toContainText('nicht erreichbar');
  });
});

const watching = (page) => page.getByRole('button', { name: 'Schaue ich', exact: true });

test('„Schaue ich“ von der Suche bis zur letzten Staffel', async ({ page }) => {
  await page.goto('/#/?status=laeuft');
  await expect(page.getByText('Du schaust gerade keine Serie')).toBeVisible();
  await (await pick(page, 'dark')).getByRole('button', { name: 'Schaue ich gerade' }).click();
  await expect(card(page, 'Dark')).toContainText('Staffel 1');
  await card(page, 'Dark').click();
  for (const season of [1, 2, 3]) {
    await expect(page.locator(`[data-rate="${season}"]`)).toContainText('Läuft');
    await page.getByRole('button', { name: 'Gesehen', exact: true }).click();
    const select = page.getByLabel('Was hast du gesehen?');
    await expect(select).toHaveValue(`${season}`);
    await page.getByRole('button', { name: 'Speichern', exact: true }).click();
    await expect(page.locator('[data-id]')).toHaveCount(season);
  }
  await expect(watching(page)).toHaveAttribute('aria-pressed', 'false');
  await expect(page.getByRole('button', { name: 'Gesehen', exact: true })).toHaveAttribute('aria-pressed', 'true');
});

test('Auf der Serienseite anfangen und wieder nur vormerken', async ({ page }) => {
  await page.goto('/#/titel/film/949');
  await expect(page.getByRole('button', { name: 'Gesehen', exact: true })).toBeVisible();
  await expect(watching(page)).toHaveCount(0);
  await page.goto('/#/titel/serie/70523');
  await watching(page).click();
  await expect(watching(page)).toHaveAttribute('aria-pressed', 'true');
  await expect(watching(page)).toBeFocused();
  await page.setViewportSize({ width: 320, height: 640 });
  expect(await designProblems(page)).toEqual([]);
  await watching(page).click();
  await expect(watching(page)).toHaveAttribute('aria-pressed', 'false');
  await expect(page.getByRole('button', { name: 'Watchlist', exact: true })).toHaveAttribute('aria-pressed', 'true');
});

test('Statistik zählt richtig, filtert, zeigt Tage und geht offline', async ({ page, request, context }) => {
  await page.goto('/#/statistik');
  await expect(page.getByText('Noch keine Zahlen')).toBeVisible();
  await log(request, { tmdb_id: 949, rating: 8, watched_on: '2025-03-01' });
  await log(request, { tmdb_id: 949, rating: 9, watched_on: '2026-01-02' });
  await log(request, { tmdb_id: 603, watched_on: '2026-01-02' });
  await log(request, { ...DARK, season: 1, rating: 10, watched_on: '2026-02-03' });
  await request.post('/api/watchlist', { data: { ...DARK, started: true } });
  await request.post('/api/watchlist', { data: { kind: 'film', tmdb_id: 78 } });
  await page.goto('/');
  await page.waitForFunction(() => navigator.serviceWorker.controller);
  await page.goto('/#/statistik');
  await page.reload();
  const kpis = () => page.locator('.kpi .big-number').allTextContents();
  const panel = (name) => page.locator('.panel').filter({ has: page.getByRole('heading', { name, exact: true }) });
  await expect.poll(kpis).toEqual(['4', '4,8', '3', '1']);
  // „Heat“ zählt einmal, mit der neuesten Bewertung.
  await expect(panel('Deine Bewertungen').locator('[aria-label="4,5 Sterne: 1"]')).toBeVisible();
  await expect(panel('Deine Bewertungen').locator('[aria-label="4 Sterne: 0"]')).toBeVisible();
  await expect(panel('Pro Jahr').locator('[aria-label="2026: 3"]')).toBeVisible();
  await expect(panel('Was du siehst')).toContainText('Einzelne Staffeln1');
  await expect(panel('Dein Stand')).toContainText('Gesehen3');
  await expect(panel('Dein Stand')).toContainText('Schaue ich gerade1');
  await expect(panel('Dein Stand')).toContainText('Auf der Watchlist1');

  await page.getByLabel('Jahr').selectOption('2026');
  await page.getByRole('button', { name: 'Filme', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Filme', exact: true })).toBeFocused();
  await expect.poll(kpis).toEqual(['2', '4,5', '1', '1']);
  await expect(panel('Pro Monat').locator('[aria-label="Januar: 2"]')).toBeVisible();
  await expect(page.locator('[data-cell]')).toHaveCount(365);
  await page.locator('.heat-2[data-cell]').click();
  await expect(page.locator('[data-day]')).toContainText('2. Januar 2026: ');
  await expect(page.locator('[data-day]')).toContainText('Matrix');

  // Am Handy bleiben die Tage antippbar groß, der Kalender lässt sich verschieben.
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/#/statistik');
  expect((await page.locator('[data-cell]').last().boundingBox()).width).toBeGreaterThanOrEqual(14);
  expect(await page.locator('.heat-scroll').evaluate((el) => el.scrollLeft)).toBeGreaterThan(0);
  await page.locator('[data-cell]').last().click();
  await expect(page.locator('[data-day]')).toContainText('nichts eingetragen');
  await page.goto('/#/statistik?jahr=2026&art=film');
  await context.setOffline(true);
  await page.reload();
  await expect.poll(kpis).toEqual(['2', '4,5', '1', '1']);
});
