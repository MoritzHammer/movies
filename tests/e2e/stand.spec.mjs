import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';
import { card, clear, fakePosters, pick } from './helpers.mjs';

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

test('Serie eintragen: nur bis zu einer Folge, mit Minute', async ({ page, request }) => {
  await page.setViewportSize({ width: 320, height: 640 });
  await page.goto('/');
  let dialog = await pick(page, 'breaking');
  const what = dialog.getByLabel('Was hast du gesehen?');
  await expect(what.getByRole('option', { name: 'Staffel 2' })).toBeAttached();
  await what.selectOption('Staffel 2');
  await expect(dialog.getByLabel('Folge')).toHaveCount(0);
  // Ein leeres Datum darf das Speichern nicht aufhalten, sobald es nicht mehr zu sehen ist.
  await dialog.getByLabel('Gesehen am').fill('');
  await what.selectOption('Nur bis zu einer Folge');
  await expect(dialog.getByLabel('Gesehen am')).toBeHidden();
  await expect(dialog.getByRole('button', { name: 'Schaue ich gerade' })).toBeHidden();
  await expect(dialog.getByLabel('Staffel', { exact: true })).toHaveValue('2');
  expect(await designProblems(page)).toEqual([]);
  // Ohne Folge geht es nicht.
  await save(page);
  await expect(dialog).toBeVisible();
  await dialog.getByLabel('Folge', { exact: true }).fill('5');
  await dialog.getByLabel('Minute').fill('23');
  await save(page);
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await page.goto('/#/?status=laeuft');
  await expect(card(page, 'Breaking Bad')).toContainText('S2 F5');
  expect(await (await request.get('/api/diary')).json()).toEqual([]);

  // Beim nächsten Mal steht der alte Stand schon da. Zurück auf „Ganze Serie“ trägt wie gewohnt ein.
  dialog = await pick(page, 'breaking');
  await what.selectOption('Nur bis zu einer Folge');
  await expect(dialog.getByLabel('Folge', { exact: true })).toHaveValue('5');
  await expect(dialog.getByLabel('Minute')).toHaveValue('23');
  await what.selectOption('Ganze Serie');
  await expect(dialog.getByLabel('Folge', { exact: true })).toHaveCount(0);
  await save(page);
  await expect(page.getByRole('dialog')).toHaveCount(0);
  expect(await (await request.get('/api/diary')).json()).toMatchObject([{ tmdb_id: 1396, season: null }]);

  // Ein vorhandener Eintrag bleibt ein Eintrag.
  await page.goto('/#/titel/serie/1396');
  await page.locator('[data-id]').click();
  await expect(page.getByLabel('Was hast du gesehen?')).toBeVisible();
  await expect(page.getByLabel('Was hast du gesehen?').getByRole('option', { name: 'Nur bis zu einer Folge' })).toHaveCount(0);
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
