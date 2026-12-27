import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';

import { clear, fakePosters, log } from './helpers.mjs';

const choose = (request, kind, tmdb_ids) => request.put(`/api/favorites/${kind}`, { data: { tmdb_ids } });
const reset = async (request) => { await clear(request); await choose(request, 'film', []); await choose(request, 'serie', []); };

test.beforeEach(async ({ page, request }) => { await fakePosters(page); await reset(request); });
test.afterAll(({ request }) => reset(request));

const films = (page) => page.getByRole('region', { name: 'Lieblingsfilme' });
const names = (page) => films(page).locator('a .visually-hidden').allTextContents();

test('Lieblingsfilme auswählen, ordnen, entfernen und zurückholen', async ({ page, request }) => {
  await log(request, { tmdb_id: 603, rating: 6 });
  await log(request, { tmdb_id: 949, rating: 9 });
  await log(request, { kind: 'serie', tmdb_id: 1396, rating: 10 });
  await page.goto('/');
  await page.getByRole('navigation').getByRole('link', { name: 'Statistik' }).click();
  await expect(page.getByRole('link', { name: 'Statistik' }).first()).toHaveAttribute('aria-current', 'page');

  // Vorschläge: nur Filme, die besten zuerst.
  await films(page).getByRole('button', { name: 'Platz 1' }).click();
  const dialog = page.getByRole('dialog', { name: 'Lieblingsfilm auswählen' });
  await expect(dialog.locator('.list-row-title')).toHaveText(['Heat', 'Matrix']);
  await dialog.locator('[data-film="0"]').click();
  await expect(dialog).toHaveCount(0);
  await expect.poll(() => names(page)).toEqual(['Heat']);

  // Die Suche findet auch Ungesehenes, aber keine Serien. Doppelt geht nicht.
  await films(page).getByRole('button', { name: 'Platz 2' }).click();
  await dialog.getByRole('searchbox').fill('zwilling');
  await expect(dialog.locator('[data-film]')).toHaveCount(1);
  await dialog.getByRole('searchbox').fill('heat');
  await expect(dialog.locator('.list-row-title')).toHaveText(['Heat']);
  await dialog.locator('[data-film="0"]').click();
  await expect(page.locator('.toast')).toContainText('schon dabei');
  await dialog.getByRole('searchbox').fill('blade runner');
  await expect(dialog.locator('[data-film]')).toHaveCount(2);
  await dialog.locator('[data-film="0"]').click();
  await expect.poll(() => names(page)).toEqual(['Heat', 'Blade Runner']);

  await page.getByRole('button', { name: 'Lieblingsfilme ändern' }).click();
  await page.getByRole('button', { name: 'Blade Runner nach vorn' }).click();
  await expect.poll(() => names(page)).toEqual(['Blade Runner', 'Heat']);
  await page.getByRole('button', { name: 'Blade Runner entfernen' }).click();
  await expect.poll(() => names(page)).toEqual(['Heat']);
  await page.getByRole('button', { name: 'Rückgängig' }).click();
  await expect(page.getByRole('dialog').locator('.list-row-title')).toHaveText(['Blade Runner', 'Heat']);
  await page.keyboard.press('Escape');
  await page.reload();
  await expect.poll(() => names(page)).toEqual(['Blade Runner', 'Heat']);
});

test.describe('Ohne Service Worker', () => {
  // Sonst schickt er die Anfrage an page.route vorbei an den echten Server, je nachdem, wie schnell er startet.
  test.use({ serviceWorkers: 'block' });

  test('Schlägt das Speichern fehl, bleibt die alte Auswahl', async ({ page, request }) => {
    await choose(request, 'film', [949, 603]);
    await page.goto('/#/statistik');
    await page.route('**/api/favorites/film', (r) => r.fulfill({ status: 500, contentType: 'application/json', body: '{"message":"Kaputt."}' }));
    await page.getByRole('button', { name: 'Lieblingsfilme ändern' }).click();
    await page.getByRole('button', { name: 'Heat entfernen' }).click();
    await expect(page.locator('.toast--error')).toContainText('Kaputt.');
    await expect(page.getByRole('dialog').locator('.list-row-title')).toHaveText(['Heat', 'Matrix']);
    await expect(page.getByRole('button', { name: 'Heat entfernen' })).toBeEnabled();
  });
});

test('Lieblingstitel als Bild teilen, einzeln oder zusammen', async ({ page, request }) => {
  await choose(request, 'film', [949, 78]);
  await page.goto('/#/statistik');
  await expect(page.getByRole('button', { name: 'Lieblingsserien teilen' })).toHaveCount(0);
  await page.getByRole('button', { name: 'Lieblingsfilme teilen' }).click();
  const dialog = page.getByRole('dialog', { name: 'Teilen' });
  await expect(dialog.getByRole('img', { name: 'Lieblingsfilme: Heat, Blade Runner.' })).toBeVisible();
  await expect(dialog.getByRole('button', { name: 'Beide' })).toHaveCount(0);
  // Beide Titel stehen über Eck. Ihre Plakate sind blau und kommen wirklich im Bild an.
  const pixel = (x, y) => dialog.locator('canvas').evaluate((el, at) => [...el.getContext('2d').getImageData(...at, 1, 1).data].slice(0, 3), [x, y]);
  for (const at of [[300, 600], [780, 1400]]) {
    const [r, , b] = await pixel(...at);
    expect(b - r, `Plakat bei ${at}`).toBeGreaterThan(80);
  }
  await page.keyboard.press('Escape');

  await choose(request, 'serie', [1396]);
  await page.reload();
  await page.getByRole('button', { name: 'Lieblingsserien teilen' }).click();
  await expect(dialog.getByRole('img', { name: 'Lieblingsserien: Breaking Bad.' })).toBeVisible();
  await dialog.getByRole('button', { name: 'Beide' }).click();
  await expect(dialog.getByRole('img', { name: 'Lieblingsfilme: Heat, Blade Runner. Lieblingsserien: Breaking Bad.' })).toBeVisible();
  const download = page.waitForEvent('download');
  await dialog.getByRole('button', { name: 'Bild speichern' }).click();
  expect((await download).suggestedFilename()).toBe('lieblingsfilme-und-lieblingsserien.jpg');
});

test('Bewertungen stehen nach Sternen, eine Säule führt dorthin', async ({ page, request }) => {
  await log(request, { tmdb_id: 949, rating: 4, watched_on: '2025-01-02' });
  await log(request, { tmdb_id: 949, rating: 9 });
  await log(request, { tmdb_id: 603, rating: 6, watched_on: '2025-01-02' });
  await log(request, { kind: 'serie', tmdb_id: 1396, season: 2, rating: 9 });
  await log(request, { tmdb_id: 78 });
  await page.goto('/#/statistik');
  await page.getByRole('listitem', { name: '4,5 Sterne: 2' }).click();
  await expect(page).toHaveURL(/#\/bewertungen\?sterne=9$/);
  await expect(page.getByRole('heading', { level: 2 })).toHaveText(['4,5 Sterne', '3 Sterne']);
  await expect(page.locator('[data-rating="9"]')).toContainText('2 Titel');
  await expect(page.locator('[data-rating="9"]')).toContainText('Staffel 2');

  // In einem Jahr zählt die Bewertung aus diesem Jahr.
  await page.getByLabel('Jahr').selectOption('2025');
  await expect(page.getByRole('heading', { level: 2 })).toHaveText(['3 Sterne', '2 Sterne']);
  await page.getByRole('button', { name: 'Serien', exact: true }).click();
  await expect(page.getByText('Noch keine Bewertung')).toBeVisible();
});

test('Volle Statistik und Dialoge halten die Designregeln ein', async ({ page, request }) => {
  // Sonst misst der Kontrast mitten im Farbwechsel des Knopfes unter der Maus.
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await choose(request, 'film', [949, 603, 78, 1]);
  await choose(request, 'serie', [1396, 702, 70523]);
  for (const [i, tmdb_id] of [949, 603, 348, 78, 335984, 582, 832, 19, 129, 976893].entries()) await log(request, { tmdb_id, rating: i + 1 });
  for (const [width, height] of [[320, 640], [390, 844], [1440, 900]]) {
    await page.setViewportSize({ width, height });
    for (const path of ['#/bewertungen', '#/statistik']) {
      await page.goto(`/${path}`);
      await page.reload();
      await expect(page.getByRole('button', { name: 'Serien', exact: true })).toBeVisible();
      expect(await designProblems(page), `${path} bei ${width}`).toEqual([]);
    }
    await page.getByRole('button', { name: 'Lieblingsfilme ändern' }).click();
    expect(await designProblems(page)).toEqual([]);
    await page.keyboard.press('Escape');
    await page.getByRole('button', { name: 'Lieblingsfilme teilen' }).click();
    await expect(page.getByRole('dialog').locator('canvas')).toBeVisible();
    expect(await designProblems(page)).toEqual([]);
    await page.keyboard.press('Escape');
    await page.getByRole('button', { name: 'Lieblingsserie auswählen, Platz 4' }).click();
    expect(await designProblems(page)).toEqual([]);
    await page.keyboard.press('Escape');
  }
});

test('Balken und Säulen haben die Länge ihrer Zahl', async ({ page, request }) => {
  await clear(request);
  await log(request, { tmdb_id: 949, rating: 8 });
  await page.goto('/#/statistik');
  const bar = page.locator('.bar-row', { hasText: 'Filme' }).locator('.bar-track');
  await expect.poll(() => bar.evaluate((el) => el.firstElementChild.offsetWidth / el.offsetWidth)).toBe(1);
  await expect.poll(() => page.locator('.rating-columns .column-bar').evaluateAll((all) => all.filter((el) => el.offsetHeight > 20).length)).toBe(1);
  await expect(page.locator('[data-vars]')).toHaveCount(0);
});
