import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';
import { card, clear, fakePosters } from './helpers.mjs';

test.beforeEach(async ({ page, request }) => { await fakePosters(page); await clear(request); });

const stand = (page) => page.locator('[data-status="stand"]');
/** Vor dem Anfangen steckt der Stand unter „Planen“. */
const plan = (page) => page.getByText('Planen', { exact: true }).click();
const save = (page) => page.getByRole('dialog').getByRole('button', { name: 'Speichern', exact: true }).click();

test('Serie: Staffel, Folge und Minute merken, ändern, löschen und zurückholen', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 640 });
  await page.goto('/#/titel/serie/1396');
  await plan(page);
  await expect(stand(page)).toHaveText('Stand merken');
  await stand(page).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByLabel('Folge')).toBeFocused();
  expect(await designProblems(page)).toEqual([]);
  // Ohne Folge geht es nicht.
  await save(page);
  await expect(dialog).toBeVisible();
  await dialog.getByLabel('Staffel').fill('2');
  await dialog.getByLabel('Folge').fill('5');
  await dialog.getByLabel('Minute').fill('23');
  await save(page);
  await expect(stand(page)).toHaveText('Stand: Staffel 2, Folge 5, Minute 23');
  await expect(stand(page)).toBeFocused();
  await expect(page.getByRole('button', { name: 'Schaue ich' })).toHaveAttribute('aria-pressed', 'true');
  await expect(page.locator('[data-rate="2"]')).toContainText('Läuft');
  expect(await designProblems(page)).toEqual([]);

  // Bei der nächsten Folge zählt die alte Minute nicht mehr.
  await stand(page).click();
  await dialog.getByLabel('Folge').fill('6');
  await expect(dialog.getByLabel('Minute')).toHaveValue('');
  await page.keyboard.press('Enter');
  await expect(stand(page)).toHaveText('Stand: Staffel 2, Folge 6');
  await page.goto('/#/?status=laeuft');
  await expect(card(page, 'Breaking Bad')).toContainText('S2 F6');
  expect(await designProblems(page)).toEqual([]);

  await page.goto('/#/titel/serie/1396');
  await stand(page).click();
  await dialog.getByRole('button', { name: 'Stand löschen' }).click();
  await expect(stand(page)).toHaveText('Stand merken');
  await expect(page.getByRole('button', { name: 'Schaue ich' })).toHaveAttribute('aria-pressed', 'true');
  await page.getByRole('button', { name: 'Rückgängig' }).click();
  await expect(stand(page)).toHaveText('Stand: Staffel 2, Folge 6');
});

test('Serie: Ist die Staffel gesehen, ist der Stand weg', async ({ page, request }) => {
  await request.put('/api/watchlist/position', { data: { kind: 'serie', tmdb_id: 1396, season: 2, episode: 13 } });
  await page.goto('/#/titel/serie/1396');
  await page.getByRole('button', { name: 'Gesehen', exact: true }).click();
  await expect(page.getByLabel('Was hast du gesehen?')).toHaveValue('2');
  await save(page);
  await expect(stand(page)).toHaveText('Stand merken');
  await expect(page.locator('[data-rate="3"]')).toContainText('Läuft');
  await page.getByRole('button', { name: 'Rückgängig' }).click();
  await expect(stand(page)).toHaveText('Stand: Staffel 2, Folge 13');
});

test('Film: Minute merken, er steht unter „Läuft“, bis er gesehen ist', async ({ page }) => {
  await page.goto('/#/titel/film/949');
  await plan(page);
  await stand(page).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByLabel('Folge')).toHaveCount(0);
  await dialog.getByLabel('Minute, von 170').fill('45');
  await save(page);
  await expect(stand(page)).toHaveText('Stand: Minute 45 von 170');
  await page.goto('/#/?status=laeuft');
  await expect(card(page, 'Heat')).toContainText('Min. 45');
  await page.goto('/#/?status=watchlist');
  await expect(page.getByText('Noch nichts vorgemerkt')).toBeVisible();
  await page.goto('/#/titel/film/949');
  await page.getByRole('button', { name: 'Gesehen', exact: true }).click();
  await save(page);
  await expect(stand(page)).toHaveText('Stand merken');
  await page.goto('/#/?status=laeuft');
  await expect(page.getByText('Du schaust gerade nichts')).toBeVisible();
});
