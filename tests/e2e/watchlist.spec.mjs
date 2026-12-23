import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';
import { clear, fakePosters, pick, row } from './helpers.mjs';

test.beforeEach(async ({ page, request }) => { await fakePosters(page); await clear(request); });

test('Vormerken, „Gesehen“ ins Tagebuch, Rückgängig holt alles zurück', async ({ page }) => {
  await page.goto('/#/watchlist');
  await expect(page.getByText('Noch nichts vorgemerkt')).toBeVisible();
  await (await pick(page, 'heat')).getByRole('button', { name: 'Auf die Watchlist' }).click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(row(page)).toContainText('Heat');

  await row(page).getByRole('button', { name: 'Heat' }).click();
  await page.getByRole('dialog').locator('[data-star="5"]').click();
  await page.getByRole('button', { name: 'Speichern' }).click();
  await expect(page.getByText('Noch nichts vorgemerkt')).toBeVisible();
  await page.goto('/#/');
  await expect(row(page)).toContainText('5 ★');

  const undone = page.waitForResponse((r) => r.request().method() === 'DELETE');
  await page.getByRole('button', { name: 'Rückgängig' }).click();
  await undone;
  await page.goto('/#/watchlist');
  await expect(row(page)).toContainText('Heat');
  await page.goto('/#/');
  await expect(page.getByText('Noch nichts eingetragen')).toBeVisible();
});

test('Auf der Seite des Films vormerken und wieder entfernen', async ({ page }) => {
  await page.goto('/#/suche?q=matrix');
  await row(page).click();
  await page.getByRole('button', { name: 'Auf die Watchlist' }).click();
  await expect(page.getByRole('button', { name: 'Von der Watchlist nehmen' })).toBeFocused();
  await page.goBack();
  await expect(row(page)).toContainText('Watchlist');
  await page.goForward();
  await page.getByRole('button', { name: 'Von der Watchlist nehmen' }).click();
  await expect(page.getByRole('button', { name: 'Auf die Watchlist' })).toBeVisible();
  await page.getByRole('button', { name: 'Rückgängig' }).click();
  await expect(page.getByRole('button', { name: 'Von der Watchlist nehmen' })).toBeVisible();
});

test('Staffel eintragen: Serie bleibt vorgemerkt, Staffel lässt sich ändern', async ({ page, request }) => {
  await request.post('/api/watchlist', { data: { kind: 'serie', tmdb_id: 1396 } });
  await page.goto('/');
  const dialog = await pick(page, 'breaking');
  await expect(dialog.getByRole('option')).toHaveCount(6);
  await dialog.getByLabel('Was hast du gesehen?').selectOption('Staffel 2');
  await dialog.getByRole('button', { name: 'Speichern' }).click();
  await expect(row(page)).toContainText('Staffel 2 · 2008 · TMDB 8,9');
  await page.goto('/#/watchlist');
  await expect(row(page)).toContainText('Breaking Bad');
  await page.goto('/#/titel/serie/1396');
  await row(page).click();
  await expect(page.getByLabel('Was hast du gesehen?')).toHaveValue('2');
  await page.getByLabel('Was hast du gesehen?').selectOption('Ganze Serie');
  await page.getByRole('button', { name: 'Speichern' }).click();
  await expect(row(page)).not.toContainText('Staffel');
});

test('Watchlist und Dialog für Serien passen auf das kleine Handy', async ({ page, request }) => {
  await page.setViewportSize({ width: 320, height: 640 });
  for (const data of [{ kind: 'film', tmdb_id: 1 }, { kind: 'film', tmdb_id: 348 }, { kind: 'serie', tmdb_id: 1396 }]) await request.post('/api/watchlist', { data });
  await page.goto('/#/watchlist');
  await expect(row(page)).toHaveCount(3);
  expect(await designProblems(page)).toEqual([]);
  await page.goto('/#/titel/serie/1396');
  await page.getByRole('button', { name: 'Gesehen', exact: true }).click();
  await expect(page.getByRole('dialog')).toBeVisible();
  expect(await designProblems(page)).toEqual([]);
});

test('Offline bleiben Watchlist und Verlauf lesbar', async ({ page, context, request }) => {
  await request.post('/api/watchlist', { data: { kind: 'film', tmdb_id: 603 } });
  await request.post('/api/diary', { data: { kind: 'film', tmdb_id: 949, watched_on: '2026-01-02', note: 'Im Kino' } });
  await page.goto('/#/watchlist');
  await page.waitForFunction(() => navigator.serviceWorker.controller);
  await page.reload();
  await expect(row(page)).toContainText('Matrix');
  await page.goto('/#/');
  await expect(row(page)).toContainText('Heat');
  const cached = () => page.evaluate(async () => (await (await caches.open('kit-data')).keys()).map((r) => new URL(r.url).pathname).sort());
  await expect.poll(cached).toEqual(['/__kit_owner', '/api/diary', '/api/watchlist']);
  await context.setOffline(true);
  await row(page).click();
  await expect(row(page)).toContainText('Im Kino');
  await page.goto('/#/watchlist');
  await expect(row(page)).toContainText('Matrix');
});
