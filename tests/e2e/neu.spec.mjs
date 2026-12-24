import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';
import { clear, fakePosters, log, pick, row } from './helpers.mjs';

const JELLYFIN = `http://127.0.0.1:${process.env.TEST_JELLYFIN_PORT || '4192'}`;
const watched = (request, data = {}) => request.post(`${JELLYFIN}/watched`, { data });
const DARK = { kind: 'serie', tmdb_id: 70523 };

test.beforeEach(async ({ page, request }) => { await fakePosters(page); await clear(request); await watched(request); });
test.afterAll(({ request }) => watched(request));

test('Jellyfin: Vorschlag bewerten, Rückgängig und ausblenden', async ({ page, request }) => {
  await watched(request, {
    films: [{ tmdb: 949, day: '2026-03-07' }, { tmdb: 603, day: '2026-03-01' }],
    // Staffel 1 ganz, Staffel 2 halb gesehen.
    episodes: [{ show: 1396, season: 1, number: 1, day: '2026-02-01' }, { show: 1396, season: 1, number: 2, day: '2026-02-02' }, { show: 1396, season: 2, number: 1, day: '2026-02-03' }],
  });
  await page.goto('/');
  const hint = page.locator('.news-hint');
  await expect(hint).toContainText('3 Vorschläge aus Jellyfin');
  await hint.click();
  await expect(row(page)).toHaveCount(3);
  await expect(row(page).nth(2)).toContainText('Staffel 1');
  expect(await designProblems(page)).toEqual([]);

  await row(page).nth(2).getByRole('button', { name: 'Breaking Bad' }).first().click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByLabel('Gesehen am')).toHaveValue('2026-02-02');
  await expect(dialog.getByLabel('Was hast du gesehen?')).toHaveValue('1');
  await dialog.locator('[data-star="5"]').click();
  await dialog.getByRole('button', { name: 'Speichern' }).click();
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
  await expect(page.getByText('Noch nichts eingetragen')).toBeVisible();
  await expect(hint).toHaveCount(0);

  // Noch einmal gesehen erscheint wieder.
  await watched(request, { films: [{ tmdb: 949, day: '2026-04-01' }] });
  await page.reload();
  await expect(hint).toContainText('1 Vorschlag aus Jellyfin');
});

test('Neue Staffel einer gesehenen Serie, Ausblenden gilt', async ({ page, request }) => {
  await log(request, { ...DARK, season: 1, watched_on: '2025-01-02' });
  await page.goto('/');
  await expect(page.locator('.news-hint')).toContainText('Neue Staffel: Dark');
  await page.locator('.news-hint').click();
  await expect(row(page)).toContainText('Staffel 3, seit 1. Februar 2026');
  await page.getByRole('button', { name: '„Dark“ ausblenden' }).click();
  await expect(page.getByText('Nichts Neues')).toBeVisible();
  await page.getByRole('button', { name: 'Rückgängig' }).click();
  await expect(row(page)).toHaveCount(1);
  await row(page).getByRole('link').click();
  await expect(page.getByRole('heading', { name: 'Dark', level: 1 })).toBeVisible();
});

test('Klemmt Jellyfin, bleibt das Tagebuch lesbar und die Seite nennt den Grund', async ({ page, request }) => {
  await log(request, { tmdb_id: 949 });
  await page.route('**/api/news', (r) => r.fulfill({ json: { seasons: [], seen: [], more: false, jellyfin: true, problem: 'Jellyfin ist gerade nicht erreichbar.' } }));
  await page.goto('/');
  await expect(row(page)).toHaveCount(1);
  await expect(page.locator('.news-hint')).toHaveCount(0);
  await page.goto('/#/neu');
  await expect(page.getByRole('alert')).toContainText('nicht erreichbar');
});

test('„Schaue ich gerade“ von der Suche bis zur letzten Staffel', async ({ page }) => {
  await page.goto('/#/watchlist');
  await (await pick(page, 'dark')).getByRole('button', { name: 'Schaue ich gerade' }).click();
  await expect(page.getByRole('heading', { name: 'Schaue ich gerade' })).toBeVisible();
  await expect(page.getByText('Noch nichts vorgemerkt')).toHaveCount(0);
  for (const season of [1, 2, 3]) {
    if (season > 1) await expect(row(page)).toContainText(`Als Nächstes Staffel ${season}`);
    await row(page).getByRole('button').click();
    const select = page.getByLabel('Was hast du gesehen?');
    await expect(select.getByRole('option')).toHaveCount(4);
    if (season > 1) await expect(select).toHaveValue(`${season}`);
    await select.selectOption(`Staffel ${season}`);
    await page.getByRole('button', { name: 'Speichern' }).click();
    await expect(page.getByRole('dialog')).toHaveCount(0);
  }
  await expect(page.getByText('Noch nichts vorgemerkt')).toBeVisible();
});

test('Auf der Serienseite anfangen und wieder nur vormerken', async ({ page, request }) => {
  await page.goto('/#/titel/film/949');
  await expect(page.getByRole('button', { name: 'Gesehen', exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Schaue ich gerade' })).toHaveCount(0);
  await page.goto('/#/titel/serie/70523');
  const button = page.getByRole('button', { name: 'Schaue ich gerade' });
  await button.click();
  await expect(button).toHaveAttribute('aria-pressed', 'true');
  await expect(button).toBeFocused();
  await request.post('/api/watchlist', { data: { kind: 'film', tmdb_id: 949 } });
  await page.setViewportSize({ width: 320, height: 640 });
  await page.goto('/#/watchlist');
  await expect(page.getByRole('heading', { name: 'Vorgemerkt' })).toBeVisible();
  expect(await designProblems(page)).toEqual([]);
  await page.goto('/#/titel/serie/70523');
  await button.click();
  await expect(button).toHaveAttribute('aria-pressed', 'false');
  await expect(page.getByRole('button', { name: 'Von der Watchlist nehmen' })).toBeVisible();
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
  await page.goto('/#/watchlist');
  await page.waitForFunction(() => navigator.serviceWorker.controller);
  await page.goto('/#/statistik');
  await page.reload();
  const kpis = () => page.locator('.kpi .big-number').allTextContents();
  const panel = (name) => page.locator('.panel').filter({ has: page.getByRole('heading', { name, exact: true }) });
  await expect.poll(kpis).toEqual(['4', '4,5', '3', '1']);
  await expect(panel('Sterne').locator('[aria-label="4,5 Sterne: 1"]')).toBeVisible();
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
