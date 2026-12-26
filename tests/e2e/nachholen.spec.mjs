import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';
import { clear, fakePosters, log } from './helpers.mjs';

test.beforeEach(async ({ page, request }) => { await fakePosters(page); await clear(request); });

test('Bewertungen nachholen: Sterne antippen, dann kommt der nächste', async ({ page, request }) => {
  await log(request, { tmdb_id: 949, watched_on: '2026-01-04' });
  await log(request, { tmdb_id: 603, watched_on: '2026-01-03' });
  await log(request, { kind: 'serie', tmdb_id: 1396, season: 2, watched_on: '2026-01-02' });
  // Schon einmal bewertet zählt nicht als offen.
  await log(request, { tmdb_id: 78, watched_on: '2026-01-05' });
  await log(request, { tmdb_id: 78, watched_on: '2025-01-05', rating: 8 });
  await page.goto('/#/statistik');
  await page.getByRole('link', { name: '3 Titel ohne Sterne nachholen' }).click();
  await expect(page.getByRole('status').first()).toHaveText('1 von 3');
  for (const [width, height] of [[320, 640], [1440, 900]]) {
    await page.setViewportSize({ width, height });
    expect(await designProblems(page)).toEqual([]);
  }
  // Der zweite Tipp macht aus vier Sternen dreieinhalb, erst dann geht es weiter.
  await page.locator('[data-star="4"]').click();
  await page.locator('[data-star="4"]').click();
  await expect(page.getByRole('heading', { name: 'Matrix' })).toBeVisible();
  await page.getByRole('button', { name: 'Überspringen' }).click();
  await expect(page.getByText('Staffel 2')).toBeVisible();
  await page.getByRole('button', { name: 'Zurück' }).click();
  await expect(page.getByRole('heading', { name: 'Matrix' })).toBeVisible();
  await page.getByRole('button', { name: 'Überspringen' }).click();
  await page.locator('[data-star="5"]').click();
  await page.getByRole('button', { name: 'Weiter' }).click();
  await expect(page.getByText('2 von 3 bewertet.')).toBeVisible();
  expect(await designProblems(page)).toEqual([]);
  const ratings = (await (await request.get('/api/diary')).json()).map((e) => [e.title, e.rating]);
  expect(ratings).toEqual([['Blade Runner', null], ['Heat', 7], ['Matrix', null], ['Breaking Bad', 10], ['Blade Runner', 8]]);
});

test('Heute vor Jahren steht über dem Tagebuch, das nächste Jahr zählt', async ({ page, request }) => {
  // Ein fester Tag, sonst fehlte der 29. Februar im Vorjahr.
  await page.clock.setFixedTime(new Date('2026-06-15T12:00:00'));
  await log(request, { tmdb_id: 949, watched_on: '2024-06-15', rating: 9 });
  await log(request, { tmdb_id: 603, watched_on: '2020-06-15' });
  await page.goto('/#/tagebuch');
  const memory = page.getByRole('region', { name: 'Heute vor 2 Jahren' });
  await expect(memory.getByRole('link')).toHaveCount(1);
  await expect(memory).toContainText('4,5 ★');
  await page.setViewportSize({ width: 320, height: 640 });
  expect(await designProblems(page)).toEqual([]);
  await log(request, { tmdb_id: 78, watched_on: '2025-06-15' });
  await page.reload();
  await expect(page.getByRole('region', { name: 'Heute vor einem Jahr' })).toContainText('Blade Runner');
  await page.goto('/#/tagebuch?jahr=2020');
  await expect(page.getByRole('region', { name: /^Heute vor/ })).toHaveCount(0);
});
