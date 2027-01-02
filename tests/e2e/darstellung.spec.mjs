import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';
import { card, clear, fakePosters, log } from './helpers.mjs';

const back = (page) => page.locator('#back a');

test.beforeEach(async ({ page, request }) => { await fakePosters(page); await clear(request); });

test('Bunt und Hintergrund wirken sofort und bleiben nach dem Neuladen', async ({ page }) => {
  const blocked = [];
  page.on('console', (m) => { if (m.type() === 'error') blocked.push(m.text()); });
  const layer = () => page.evaluate(() => getComputedStyle(document.body, '::before').backgroundImage);
  await page.goto('/#/mehr');
  await page.getByRole('link', { name: 'Einstellungen' }).click();
  await page.getByRole('link', { name: 'Darstellung' }).click();
  await page.getByRole('button', { name: 'Bunt' }).click();
  await page.getByRole('button', { name: 'Terrazzo' }).click();
  await page.reload();
  await expect(page.getByRole('button', { name: 'Bunt' })).toHaveAttribute('aria-pressed', 'true');
  expect(await layer()).toContain('data:image/svg+xml');
  await page.setViewportSize({ width: 320, height: 640 });
  await page.getByRole('button', { name: 'Alle 24 anzeigen' }).click();
  await page.evaluate(() => scrollTo(0, 0));
  expect(await designProblems(page)).toEqual([]);
  await expect(back(page)).toBeHidden();
  await page.locator('.settings-back').click();
  await expect(page.getByRole('link', { name: 'Darstellung' })).toContainText('Bunt');
  await page.goto('/#/darstellung');
  await page.getByRole('button', { name: 'Schlicht' }).click();
  expect(await layer()).toBe('none');
  expect(blocked).toEqual([]);
});

test('Zurück führt dorthin, wo man herkam, samt Auswahl', async ({ page, request }) => {
  await log(request, { tmdb_id: 949, rating: 8 });
  await page.goto('/#/');
  await expect(back(page)).toBeHidden();
  await page.getByRole('button', { name: 'Gesehen', exact: true }).click();
  await card(page, 'Heat').click();
  await expect(back(page)).toHaveText('← Sammlung');
  await back(page).click();
  await expect(page).toHaveURL(/#\/\?status=gesehen$/);

  await page.goto('/#/statistik');
  await page.getByRole('link', { name: 'Alle nach Sternen ansehen' }).click();
  await card(page).first().click();
  await expect(back(page)).toHaveText('← Deine Bewertungen');
  await back(page).click();
  await expect(back(page)).toHaveText('← Statistik');

  // Direkt geöffnet gibt es keine Vorgeschichte.
  await page.goto('/#/gruppen');
  await page.reload();
  await expect(back(page)).toHaveText('← Freunde');
});

test('Alte Adressen führen in die Einstellungen, am Rechner geht es über den Namen dorthin', async ({ page }) => {
  for (const [old, now] of [['darstellung', /#\/settings\/darstellung$/], ['dienste', /#\/settings\/dienste$/], ['import', /#\/settings\/werkzeuge\?sec=sec-import$/]]) {
    await page.goto(`/#/${old}`);
    await expect(page).toHaveURL(now);
  }
  await expect(page.getByRole('button', { name: 'Dateien auswählen' })).toBeVisible();
  await page.goto('/#/tagebuch');
  await expect(page.locator('.nav-tabs').getByRole('link', { name: 'Mehr' })).toHaveCount(0);
  await page.locator('[data-user-pill]').click();
  await expect(page.getByRole('heading', { name: 'Konto', level: 1 })).toBeVisible();
  await page.getByRole('link', { name: /^Hilfe/ }).click();
  await expect(page.getByRole('img', { name: 'The Movie Database (TMDB)' })).toBeVisible();
  await expect(page.getByRole('link', { name: /^Version / })).toHaveAttribute('href', /\/releases\/tag\/v\d+\.\d+\.\d+$/);
});

test('Am Handy steht TMDB als Quelle unter Mehr', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/#/mehr');
  await expect(page.getByRole('img', { name: 'The Movie Database (TMDB)' })).toBeVisible();
});
