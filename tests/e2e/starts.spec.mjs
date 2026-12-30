import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';
import { clear, fakePosters, log, row } from './helpers.mjs';

const NTFY = `http://127.0.0.1:${process.env.TEST_NTFY_PORT || '4195'}`;

test.beforeEach(async ({ page, request }) => { await fakePosters(page); await clear(request); await request.delete('/api/notices'); });

test('Kommende Starts: Filme der Watchlist und neue Staffeln nach Tag', async ({ page, request }) => {
  await page.goto('/#/starts');
  await expect(page.getByText('Noch kein Termin')).toBeVisible();
  for (const tmdb_id of [990, 949]) await request.post('/api/watchlist', { data: { kind: 'film', tmdb_id } });
  await log(request, { kind: 'serie', tmdb_id: 991, season: 1 });
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/#/?status=watchlist');
  await expect(page.getByRole('link', { name: 'Kommende Starts' })).toBeHidden();
  await page.locator('.bottom-nav').getByRole('link', { name: 'Mehr' }).click();
  await page.getByRole('link', { name: 'Kommende Starts' }).click();
  await expect(page.locator('.bottom-nav a[aria-current]')).toHaveText('Mehr');
  await expect(row(page)).toHaveCount(3);
  await expect(row(page).nth(0)).toContainText('Morgenland');
  await expect(row(page).nth(0)).toContainText('Kinostart');
  await expect(row(page).nth(1)).toContainText('Zum Streamen oder Kaufen');
  await expect(row(page).nth(2)).toContainText('Staffel 2');
  await expect(page.getByRole('heading', { level: 2 })).toHaveText(['März 2099', 'Juni 2099', 'Januar 2100', 'Nachricht aufs Handy']);
  await page.setViewportSize({ width: 320, height: 640 });
  expect(await designProblems(page)).toEqual([]);
});

test('Nachricht über ntfy: Probe, abgelehntes Thema, ausschalten', async ({ page, request }) => {
  await page.goto('/#/starts');
  const topic = page.getByLabel('Dein Thema bei ntfy');
  await topic.fill('verboten');
  await page.getByRole('button', { name: 'Einschalten' }).click();
  await expect(page.locator('.toast--error')).toContainText('erlaubt das Senden an dieses Thema nicht');
  await expect(topic).toHaveValue('verboten');
  await topic.fill('mein-kino');
  await page.getByRole('button', { name: 'Einschalten' }).click();
  await expect(page.getByText('Am Starttag kommt eine Nachricht an mein-kino')).toBeVisible();
  expect((await (await request.get(`${NTFY}/sent`)).json()).at(-1)).toMatchObject({ topic: 'mein-kino', title: 'Movies' });
  await page.getByRole('button', { name: 'Ausschalten' }).click();
  await expect(topic).toBeVisible();
  await page.getByRole('button', { name: 'Rückgängig' }).click();
  await expect(page.getByRole('button', { name: 'Probe schicken' })).toBeVisible();
});
