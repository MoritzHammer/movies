import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';
import { card, clear, fakePosters, log, row } from './helpers.mjs';

test.beforeEach(async ({ page, request }) => { await fakePosters(page); await clear(request); });

test('Titel aus der Sammlung entfernen und zurückholen', async ({ page, request }) => {
  await log(request, { tmdb_id: 949, rating: 8 });
  await log(request, { tmdb_id: 949, watched_on: '2025-01-02' });
  await page.goto('/#/titel/film/949');
  await expect(row(page)).toHaveCount(2);
  await page.setViewportSize({ width: 320, height: 640 });
  expect(await designProblems(page)).toEqual([]);
  const remove = page.getByRole('button', { name: 'Aus meiner Sammlung entfernen' });
  await remove.click();
  await expect(page.getByText('Noch nicht gesehen.')).toBeVisible();
  await expect(remove).toHaveCount(0);
  await expect(page.getByRole('heading', { name: 'Heat', level: 1 })).toBeFocused();
  await page.locator('.toast').getByRole('button', { name: 'Rückgängig' }).click();
  await expect(row(page)).toHaveCount(2);

  // Ungesehenes von der Watchlist geht genauso.
  await clear(request);
  await request.post('/api/watchlist', { data: { kind: 'film', tmdb_id: 603 } });
  await page.goto('/#/titel/film/603');
  await remove.click();
  await expect(remove).toHaveCount(0);
  await page.goto('/#/?status=alle');
  await expect(card(page, 'Matrix')).toHaveCount(0);
});

test('Falschen Titel berichtigen: Datum, Sterne und Notiz ziehen um', async ({ page, request }) => {
  await log(request, { tmdb_id: 949, rating: 8, note: 'im Kino' });
  await page.goto('/#/titel/film/949');
  await page.getByRole('button', { name: 'Falscher Titel?' }).click();
  const dialog = page.getByRole('dialog', { name: 'Falscher Titel?' });
  await dialog.getByRole('searchbox').fill('heat');
  await dialog.locator('[data-film="0"]').click();
  await expect(page.locator('.toast')).toContainText('derselbe Titel');
  await dialog.getByRole('searchbox').fill('matrix');
  await expect(dialog.locator('[data-film="0"]')).toContainText('Matrix');
  await page.setViewportSize({ width: 320, height: 640 });
  expect(await designProblems(page)).toEqual([]);
  await dialog.locator('[data-film="0"]').click();
  await expect(page.getByRole('heading', { name: 'Matrix', level: 1 })).toBeVisible();
  await expect(row(page)).toContainText('2. Januar 2026');
  await expect(row(page)).toContainText('im Kino');
  await expect(row(page)).toContainText('4 ★');
  await page.locator('.toast', { hasText: 'Matrix' }).getByRole('button', { name: 'Rückgängig' }).click();
  await expect(page.getByRole('heading', { name: 'Heat', level: 1 })).toBeVisible();
  await expect(row(page)).toContainText('im Kino');
});
