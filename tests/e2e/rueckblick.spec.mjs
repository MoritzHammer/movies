import { expect, test } from '@playwright/test';
import { clear, fakePosters, log } from './helpers.mjs';

test.beforeEach(async ({ page, request }) => { await fakePosters(page); await clear(request); });

test('Jahresrückblick: Zahlen, Jahr wechseln und Bild speichern', async ({ page, request }) => {
  await page.goto('/#/rueckblick');
  await expect(page.getByText('Noch kein Rückblick')).toBeVisible();
  // Heat 170 Min. zweimal, eine Staffel mit 2 Folgen zu 47 Min.: zusammen 7,2 Stunden.
  await log(request, { tmdb_id: 949, rating: 9, watched_on: '2026-01-02' });
  await log(request, { tmdb_id: 949, rating: 10, watched_on: '2026-02-02' });
  await log(request, { kind: 'serie', tmdb_id: 1396, season: 1, rating: 8, watched_on: '2026-03-02' });
  await log(request, { tmdb_id: 78, rating: 6, watched_on: '2025-03-02' });
  await page.goto('/#/statistik');
  await page.getByLabel('Jahr', { exact: true }).selectOption('2026');
  await page.getByRole('link', { name: 'Jahresrückblick zum Teilen' }).click();
  await expect(page.getByRole('img', { name: '2026: 2 Filme, 1 Serie, 7 Stunden. Am besten: Heat, Breaking Bad.' })).toBeVisible();
  await page.getByLabel('Jahr', { exact: true }).selectOption('2025');
  await expect(page.getByRole('img', { name: '2025: 1 Film, 0 Serien, 2 Stunden.' })).toBeVisible();
  const download = page.waitForEvent('download');
  await page.getByRole('button', { name: 'Bild speichern' }).click();
  expect((await download).suggestedFilename()).toBe('filmjahr-2025.jpg');
});

test('Ohne Laufzeit steht dabei, dass Stunden fehlen', async ({ page, request }) => {
  await log(request, { tmdb_id: 1 });
  await page.goto('/#/rueckblick');
  await expect(page.getByText('Bei 1 Eintrag fehlt die Laufzeit')).toBeVisible();
});
