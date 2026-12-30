import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';

import { clear, fakePosters, log } from './helpers.mjs';

const EMPTY = { names: ['', '', '', '', ''], layout: [], removed: [] };
const reset = async (request) => {
  await clear(request);
  for (const year of [0, 2025, 2026]) await request.put(`/api/tierlist/${year}`, { data: EMPTY });
};

test.beforeEach(async ({ page, request }) => { await fakePosters(page); await reset(request); });
test.afterAll(({ request }) => reset(request));

const tier = (page, name) => page.locator('.tier-board').getByRole('region', { name, exact: true });
const names = (page, name) => tier(page, name).getByRole('button').evaluateAll((all) => all.map((b) => b.getAttribute('aria-label')));
const film = (page, title) => page.locator('.tier-board').getByRole('button', { name: title, exact: true });
const target = (page, name) => page.getByRole('group', { name: 'Verschieben nach' }).getByRole('button', { name, exact: true });

/** Matrix und Heat oben, Blade Runner unten. Der Film ohne Sterne und die Serie fehlen. */
async function fill(request) {
  await log(request, { tmdb_id: 949, rating: 9 });
  await log(request, { tmdb_id: 603, rating: 10 });
  await log(request, { tmdb_id: 78, rating: 2 });
  await log(request, { tmdb_id: 1 });
  await log(request, { kind: 'serie', tmdb_id: 1396, rating: 10 });
}

test('Tierlist: nach Sternen, verschieben, weglassen, zurücksetzen', async ({ page, request }) => {
  await fill(request);
  await page.goto('/#/statistik?jahr=2026');
  await page.getByRole('link', { name: 'Film-Tierlist' }).click();
  await expect(page.getByRole('heading', { name: 'Tierlist', level: 1 })).toBeVisible();
  await expect.poll(() => names(page, '4,5 bis 5 ★')).toEqual(['Matrix', 'Heat']);
  expect(await names(page, '0,5 bis 1 ★')).toEqual(['Blade Runner']);
  await expect(page.locator('.tier-film')).toHaveCount(3);
  await expect(page.getByRole('link', { name: '1 Film ohne Sterne fehlt hier' })).toHaveAttribute('href', '#/aufraeumen');
  await expect(page.getByRole('button', { name: 'Nach Sternen sortieren' })).toBeHidden();

  // Über die Leiste in einen anderen Rang.
  await film(page, 'Heat').click();
  await target(page, '2,5 bis 3 ★').click();
  await expect.poll(() => names(page, '2,5 bis 3 ★')).toEqual(['Heat']);
  await expect(film(page, 'Heat')).toBeFocused();
  await expect(page.getByRole('status').filter({ hasText: '„Heat“: 2,5 bis 3 ★, Platz 1' })).toHaveCount(1);

  // Auf einen anderen Film getippt, nimmt er dessen Platz ein, in beide Richtungen.
  await film(page, 'Matrix').click();
  await film(page, 'Heat').click();
  await expect.poll(() => names(page, '2,5 bis 3 ★')).toEqual(['Matrix', 'Heat']);
  await film(page, 'Matrix').click();
  await film(page, 'Heat').click();
  await expect.poll(() => names(page, '2,5 bis 3 ★')).toEqual(['Heat', 'Matrix']);

  await film(page, 'Blade Runner').click();
  await target(page, 'Nicht dabei').click();
  await expect.poll(() => names(page, 'Nicht dabei')).toEqual(['Blade Runner']);
  await page.waitForLoadState('networkidle');
  await page.reload();
  await expect.poll(() => names(page, '2,5 bis 3 ★')).toEqual(['Heat', 'Matrix']);
  expect(await names(page, 'Nicht dabei')).toEqual(['Blade Runner']);
  // Die Sterne im Tagebuch bleiben, wie sie waren.
  expect((await (await request.get('/api/diary')).json()).find((e) => e.tmdb_id === 949).rating).toBe(9);

  await page.getByRole('button', { name: 'Nach Sternen sortieren' }).click();
  await expect.poll(() => names(page, '4,5 bis 5 ★')).toEqual(['Matrix', 'Heat']);
  await page.getByRole('button', { name: 'Rückgängig' }).click();
  await expect.poll(() => names(page, '2,5 bis 3 ★')).toEqual(['Heat', 'Matrix']);
});

test('Ziehen mit der Maus, Auswahl aufheben', async ({ page, request }) => {
  await fill(request);
  await page.goto('/#/tierlist?jahr=2026');
  await page.setViewportSize({ width: 1280, height: 1400 }); // Alles im Bild, sonst scrollt der Test mitten im Ziehen.
  await film(page, 'Blade Runner').dragTo(film(page, 'Heat'));
  await expect.poll(() => names(page, '4,5 bis 5 ★')).toEqual(['Matrix', 'Blade Runner', 'Heat']);
  await film(page, 'Matrix').dragTo(tier(page, '1,5 bis 2 ★').locator('.tier-films'));
  await expect.poll(() => names(page, '1,5 bis 2 ★')).toEqual(['Matrix']);

  await film(page, 'Heat').click();
  await expect(page.getByRole('link', { name: 'Zur Seite' })).toHaveAttribute('href', '#/titel/film/949');
  await page.keyboard.press('Escape');
  await expect(page.getByRole('link', { name: 'Zur Seite' })).toBeHidden();
  await expect(film(page, 'Heat')).toBeFocused();
});

test('Jedes Jahr hat seine Liste, eigene Namen gelten weiter', async ({ page, request }) => {
  await fill(request);
  await log(request, { tmdb_id: 949, rating: 5, watched_on: '2025-05-01' });
  await page.goto('/#/tierlist?jahr=2026');
  await page.getByRole('button', { name: 'Ränge umbenennen' }).click();
  await page.getByLabel('Rang 1').fill('Meisterwerk <3');
  await page.getByRole('dialog').getByRole('button', { name: 'Speichern' }).click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect.poll(() => names(page, 'Meisterwerk <3')).toEqual(['Matrix', 'Heat']);
  // Nur umbenannt: Die Reihenfolge folgt weiter den Sternen.
  expect((await (await request.get('/api/tierlist/2026')).json()).layout).toEqual([]);

  await page.getByLabel('Jahr').selectOption('2025');
  await expect.poll(() => names(page, '2,5 bis 3 ★')).toEqual(['Heat']);
  await expect(page.locator('.tier-film')).toHaveCount(1);
  await page.getByLabel('Jahr').selectOption('Alle Jahre');
  await expect(page.locator('.tier-film')).toHaveCount(3);
  await expect(page.getByLabel('Jahr')).toHaveValue('alle');
});

test('Als Bild speichern, mit leeren Rängen', async ({ page, request }) => {
  await fill(request);
  await page.goto('/#/tierlist?jahr=2026');
  await page.getByRole('button', { name: 'Tierlist teilen' }).click();
  await expect(page.getByRole('dialog').getByRole('img')).toHaveAttribute('aria-label', 'Filmjahr 2026. 4,5 bis 5 ★: Matrix, Heat. 0,5 bis 1 ★: Blade Runner.');
  const download = page.waitForEvent('download');
  await page.getByRole('button', { name: 'Bild speichern' }).click();
  expect((await download).suggestedFilename()).toBe('tierlist-filmjahr-2026.jpg');
});

test('Mit Auswahl und vielen Filmen passt alles aufs Handy', async ({ page, request }) => {
  await fill(request);
  for (const [device, colorScheme] of [[320, 'light'], [390, 'dark'], [1440, 'light']]) {
    await page.setViewportSize({ width: device, height: 844 });
    await page.emulateMedia({ colorScheme, reducedMotion: 'reduce' });
    await page.goto('/#/statistik');
    await expect(page.getByRole('heading', { name: 'Statistik', level: 1 })).toBeVisible();
    await page.goto('/#/tierlist?jahr=2026');
    await film(page, 'Heat').click();
    await expect(target(page, 'Nicht dabei')).toBeInViewport();
    // Beim Wechsel von Tag zu Nacht hat ein Knopf für ein Bild noch die alte Schriftfarbe.
    await expect.poll(() => page.evaluate(() => document.getAnimations().length)).toBe(0);
    expect(await designProblems(page)).toEqual([]);
  }
});

test('Ohne Filme und ohne Sterne', async ({ page, request }) => {
  await page.goto('/#/tierlist');
  await expect(page.getByText('Noch keine Filme')).toBeVisible();
  await log(request, { tmdb_id: 949 });
  await page.reload();
  await expect(page.getByText('Noch keine Sterne')).toBeVisible();
});

test.describe('Ohne Service Worker', () => {
  test.use({ serviceWorkers: 'block' });

  test('Schlägt das Speichern fehl, gilt wieder der alte Stand', async ({ page, request }) => {
    await fill(request);
    await page.goto('/#/tierlist?jahr=2026');
    await page.route('**/api/tierlist/2026', (r) => (r.request().method() === 'PUT' ? r.fulfill({ status: 500, contentType: 'application/json', body: '{"message":"Kaputt."}' }) : r.continue()));
    await film(page, 'Heat').click();
    await target(page, '0,5 bis 1 ★').click();
    await expect(page.locator('.toast--error')).toContainText('Kaputt.');
    await expect.poll(() => names(page, '4,5 bis 5 ★')).toEqual(['Matrix', 'Heat']);
  });
});
