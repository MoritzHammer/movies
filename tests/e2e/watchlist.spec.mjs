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
  await page.locator('[data-id]').click();
  await expect(page.getByLabel('Was hast du gesehen?')).toHaveValue('2');
  await page.getByLabel('Was hast du gesehen?').selectOption('Ganze Serie');
  await page.getByRole('button', { name: 'Speichern' }).click();
  await expect(page.locator('[data-id]')).not.toContainText('Staffel');
});

test('Serie: Gesamtbewertung und Bewertung je Staffel stehen getrennt', async ({ page, request }) => {
  const data = { kind: 'serie', tmdb_id: 1396 };
  await request.post('/api/diary', { data: { ...data, season: 1, rating: 8, watched_on: '2025-01-01' } });
  await request.post('/api/diary', { data: { ...data, season: 1, watched_on: '2026-01-01' } });
  await page.goto('/#/titel/serie/1396');
  const rate = (name) => page.locator('[data-rate]').filter({ hasText: name });
  await expect(page.locator('[data-rate]')).toHaveCount(6);
  await expect(rate('Staffel 1')).toContainText('4 ★');
  await expect(rate('Ganze Serie')).toContainText('Bewerten');

  await rate('Ganze Serie').click();
  await page.getByRole('dialog').locator('[data-star="5"]').click();
  await page.getByRole('button', { name: 'Speichern' }).click();
  await expect(rate('Ganze Serie')).toContainText('5 ★');
  await expect(rate('Ganze Serie')).toBeFocused();
  await rate('Staffel 3').click();
  await expect(page.getByLabel('Was hast du gesehen?')).toHaveValue('3');
  await page.getByRole('dialog').locator('[data-star="3"]').click();
  await page.getByRole('button', { name: 'Speichern' }).click();
  await expect(rate('Staffel 3')).toContainText('3 ★');
  await expect(rate('Staffel 1')).toContainText('4 ★');

  // Eine vorhandene Bewertung wird geändert, nicht verdoppelt.
  await rate('Staffel 1').click();
  await expect(page.getByLabel('Gesehen am')).toHaveValue('2025-01-01');
  await page.getByRole('dialog').locator('[data-star="2"]').click();
  await page.getByRole('button', { name: 'Speichern' }).click();
  await expect(rate('Staffel 1')).toContainText('2 ★');
  await expect(page.locator('[data-id]')).toHaveCount(4);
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

test('Watchlist sortieren, die Wahl bleibt nach dem Neuladen', async ({ page, request }) => {
  for (const data of [{ kind: 'film', tmdb_id: 949 }, { kind: 'film', tmdb_id: 1 }, { kind: 'serie', tmdb_id: 1396 }, { kind: 'film', tmdb_id: 78 }]) await request.post('/api/watchlist', { data });
  await page.goto('/#/watchlist');
  const titles = () => page.locator('#main .list-row-title').allTextContents().then((all) => all.map((t) => t.slice(0, 4)));
  await expect(row(page)).toHaveCount(4);
  const added = await titles();
  await page.getByLabel('Sortieren').selectOption('Kürzeste zuerst');
  await expect.poll(titles).toEqual(['Brea', 'Blad', 'Heat', '<img']);
  await expect(row(page).first()).toContainText('47 Min. je Folge');
  await page.reload();
  await expect.poll(titles).toEqual(['Brea', 'Blad', 'Heat', '<img']);
  await page.getByLabel('Sortieren').selectOption('Beste bei TMDB');
  await expect.poll(titles).toEqual(['Brea', 'Blad', 'Heat', '<img']);
  await expect(page.getByLabel('Sortieren')).toBeFocused();
  await page.getByLabel('Sortieren').selectOption('Zuletzt hinzugefügt');
  await expect.poll(titles).toEqual(added);
});

test('Zufallstipp zieht nie zweimal denselben und führt zur Seite', async ({ page, request }) => {
  await request.post('/api/watchlist', { data: { kind: 'film', tmdb_id: 949 } });
  await page.goto('/#/watchlist');
  await expect(row(page)).toHaveCount(1);
  await expect(page.getByRole('button', { name: 'Zufallstipp' })).toHaveCount(0);
  await request.post('/api/watchlist', { data: { kind: 'film', tmdb_id: 603 } });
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

test('„Wo läuft es?“ zeigt Anbieter mit Quelle, auch bei Fehlern bleibt die Seite', async ({ page }) => {
  const box = page.locator('[data-providers]');
  await page.goto('/#/titel/film/949');
  await expect(box).toContainText('Im Abo');
  await expect(box).toContainText('Netflix');
  await expect(box).toContainText('Leihen oder kaufen');
  await expect(box.getByRole('link', { name: 'JustWatch' })).toBeVisible();
  await expect(box.getByRole('link', { name: 'TMDB' })).toHaveAttribute('href', /themoviedb\.org\/movie\/949\/watch/);
  await expect(box).not.toContainText('Kostenlos');
  await page.goto('/#/titel/film/603');
  await expect(box).toContainText('Zurzeit bei keinem Anbieter in Deutschland.');
  await page.goto('/#/titel/film/19');
  await expect(box).toContainText('lassen sich gerade nicht laden');
  await expect(page.getByRole('button', { name: 'Gesehen', exact: true })).toBeEnabled();
});

test.describe('Jellyseerr', () => {
  // Der Service Worker holt die Daten sonst an page.route vorbei, je nachdem, wie schnell er startet.
  test.use({ serviceWorkers: 'block' });

  test('Knopf führt zum selben Titel in Jellyseerr, ohne Einstellung fehlt er', async ({ page }) => {
    const link = page.getByRole('link', { name: 'In Jellyseerr anfragen' });
    await page.goto('/#/titel/film/949');
    await expect(link).toHaveAttribute('href', 'https://anfragen.example/movie/949');
    await page.goto('/#/titel/serie/1396');
    await expect(link).toHaveAttribute('href', 'https://anfragen.example/tv/1396');
    await page.route('**/api/titles/film/603', async (route) => {
      const response = await route.fetch();
      await route.fulfill({ response, json: { ...await response.json(), jellyseerr: null } });
    });
    await page.goto('/#/titel/film/603');
    await expect(page.getByRole('heading', { name: 'Wo läuft es?' })).toBeVisible();
    await expect(link).toHaveCount(0);
  });
});
