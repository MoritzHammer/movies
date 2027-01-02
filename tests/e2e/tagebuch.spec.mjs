import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';
import { clear, fakePosters, log, row } from './helpers.mjs';

test.beforeEach(async ({ page, request }) => {
  await fakePosters(page);
  await clear(request);
  await log(request, { tmdb_id: 949, rating: 9 });
  await log(request, { tmdb_id: 603, watched_on: '2025-05-01', rating: 5 });
  await log(request, { kind: 'serie', tmdb_id: 1396, season: 1, watched_on: '2025-04-01' });
});

test('Filter wirken zusammen und bleiben beim Zurückgehen', async ({ page }) => {
  await page.goto('/#/tagebuch');
  await expect(row(page)).toHaveCount(3);
  const filter = async (choices) => {
    await page.getByRole('button', { name: /^Filter/ }).click();
    for (const [label, value] of Object.entries(choices)) await page.getByRole('combobox', { name: label }).selectOption(value);
    await page.getByRole('button', { name: 'Anzeigen' }).click();
  };
  await filter({ 'Gesehen im Jahr': '2025' });
  await expect(row(page)).toHaveCount(2);
  await expect(page.getByRole('status').first()).toHaveText('2 von 3 Einträge');
  await filter({ 'Film oder Serie': 'Filme' });
  await expect(row(page)).toHaveCount(1);
  await expect(page.getByRole('button', { name: 'Filter (2)' })).toBeFocused();
  await row(page).click();
  await expect(page.getByRole('heading', { name: 'Matrix', level: 1 })).toBeVisible();
  await page.goBack();
  await expect(row(page)).toHaveCount(1);
  await filter({ Sterne: 'Ab 4 Sternen' });
  await page.getByRole('button', { name: 'Filter zurücksetzen' }).click();
  await expect(row(page)).toHaveCount(3);
  await filter({ Sterne: 'Ohne Bewertung' });
  await expect(row(page)).toContainText('Breaking Bad');
});

test('Plakatansicht bleibt nach dem Neuladen und hält die Designregeln ein', async ({ page, request }) => {
  for (const tmdb_id of [1, 19, 78, 129, 348, 582, 832]) await log(request, { tmdb_id });
  await page.goto('/#/tagebuch');
  await page.getByRole('button', { name: 'Plakate' }).click();
  await page.reload();
  await expect(page.locator('.poster-card')).toHaveCount(10);
  for (const [width, height] of [[320, 640], [390, 844], [1440, 900]]) {
    await page.setViewportSize({ width, height });
    expect(await designProblems(page)).toEqual([]);
  }
  // Gezielt das Plakat: Am 2. Januar steht Heat auch unter „Heute vor einem Jahr“.
  await page.locator('.poster-card').filter({ hasText: 'Heat' }).click();
  await expect(page.getByRole('heading', { name: 'Heat', level: 1 })).toBeVisible();
});

test('Anderes Plakat wählen und zurücknehmen', async ({ page }) => {
  await page.goto('/#/titel/film/949');
  const shown = page.locator('.title-poster img');
  await page.getByRole('button', { name: 'Plakat wählen' }).click();
  await expect(page.getByRole('button', { name: 'Plakat 1', exact: true })).toHaveAttribute('aria-pressed', 'true');
  expect(await designProblems(page)).toEqual([]);
  await page.getByRole('button', { name: 'Plakat 3', exact: true }).click();
  await expect(shown).toHaveAttribute('src', /\/949-3\.jpg$/);
  await page.goto('/#/tagebuch');
  await expect(row(page).first().locator('img')).toHaveAttribute('src', /\/949-3\.jpg$/);
  await page.goto('/#/titel/film/949');
  const restored = page.waitForResponse((r) => r.url().endsWith('/poster') && r.request().method() === 'PUT');
  await page.getByRole('button', { name: 'Rückgängig' }).click();
  await restored; // Erst gespeichert, dann weiter.
  await page.goto('/#/tagebuch');
  await expect(row(page).first().locator('img')).toHaveAttribute('src', /\/949\.jpg$/);
});

/** Farbe eines Punkts im Bild. */
const pixel = (page, x, y) => page.locator('canvas').evaluate((c, [px, py]) => [...c.getContext('2d').getImageData(px, py, 1, 1).data].slice(0, 3), [x, y]);

test('Teilen: Bild mit Plakat und Sternen als Datei', async ({ page }) => {
  await page.addInitScript(() => { navigator.canShare = () => false; });
  await page.goto('/#/titel/film/949');
  await row(page).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Teilen' }).click();
  const save = page.getByRole('button', { name: 'Bild speichern' });
  await expect(save).toBeEnabled();
  expect(await pixel(page, 540, 500)).toEqual([20, 77, 179]); // das blaue Plakat
  expect(await pixel(page, 348, 1250)).toEqual([242, 183, 5]); // erster Stern
  const download = page.waitForEvent('download');
  await save.click();
  expect((await download).suggestedFilename()).toBe('heat.jpg');
});

test('Teilen: Die Notiz steht im Bild, sobald es eine gibt', async ({ page }) => {
  await page.goto('/#/titel/film/949');
  await row(page).click();
  const inked = async () => {
    await page.getByRole('dialog').getByRole('button', { name: 'Teilen' }).click();
    const dialog = page.getByRole('dialog', { name: 'Teilen' });
    await expect(dialog.locator('[data-share]')).toBeEnabled();
    const found = await page.locator('canvas').evaluate((c) => {
      const { data } = c.getContext('2d').getImageData(80, 1130, 920, 150);
      return data.some((v, i) => i % 4 === 0 && v < 60);
    });
    // Bei jeder Länge bleibt der Rand unten frei.
    const free = await page.locator('canvas').evaluate((c) => new Set(c.getContext('2d').getImageData(0, 1300, 1080, 50).data).size);
    expect(free).toBeLessThanOrEqual(4);
    await dialog.getByRole('button', { name: 'Dialog schließen' }).click();
    return found;
  };
  await page.getByRole('dialog').getByLabel('Notiz').fill('Mit Anna im Kino. '.repeat(50));
  expect(await inked()).toBe(true);
  // Der zweite Tipp auf 4,5 Sterne entfernt die Bewertung. Ohne Sterne und Notiz ist der Bereich leer.
  await page.getByRole('dialog').getByLabel('Notiz').fill('');
  await page.getByRole('dialog').locator('[data-star="5"]').click();
  expect(await inked()).toBe(false);
});

test('Teilen am Handy übergibt die Datei, auch ohne Plakat', async ({ page, request }) => {
  await log(request, { tmdb_id: 1 });
  await page.addInitScript(() => {
    navigator.canShare = () => true;
    navigator.share = async ({ files }) => { window.shared = [files[0].type, files[0].size > 10_000]; };
  });
  await page.setViewportSize({ width: 320, height: 640 });
  await page.goto('/#/titel/film/1');
  await row(page).click();
  expect(await designProblems(page)).toEqual([]);
  await page.getByRole('dialog').getByRole('button', { name: 'Teilen' }).click();
  const share = page.getByRole('dialog', { name: 'Teilen' }).getByRole('button', { name: 'Teilen' });
  await expect(share).toBeEnabled();
  expect(await designProblems(page)).toEqual([]);
  await share.click();
  expect(await page.evaluate(() => window.shared)).toEqual(['image/jpeg', true]);
});
