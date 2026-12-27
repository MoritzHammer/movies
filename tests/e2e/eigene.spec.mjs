import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';
import { addButton, card, clear, fakePosters, row } from './helpers.mjs';

test.beforeEach(async ({ page, request }) => { await fakePosters(page); await clear(request); });

test('Was TMDB nicht kennt, selbst eintragen, ändern und wiederfinden', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 640 });
  await page.goto('/');
  await addButton(page).click();
  await page.getByRole('dialog').getByRole('searchbox').fill('Urlaub in Rom');
  await page.getByRole('button', { name: 'Selbst eintragen' }).click();
  const dialog = page.getByRole('dialog', { name: 'Selbst eintragen' });
  await expect(dialog.getByLabel('Titel')).toHaveValue('Urlaub in Rom');
  await expect(dialog.getByLabel('Staffeln')).toBeHidden();
  await dialog.getByLabel('Jahr').fill('2019');
  expect(await designProblems(page)).toEqual([]);
  await dialog.getByRole('button', { name: 'Weiter' }).click();
  const viewing = page.getByRole('dialog', { name: 'Film eintragen' });
  await expect(viewing).toContainText('Urlaub in Rom');
  await expect(viewing.getByRole('button', { name: 'Letterboxd' })).toHaveCount(0);
  await viewing.locator('[data-star="4"]').click();
  await viewing.getByRole('button', { name: 'Speichern' }).click();
  await expect(page.getByRole('dialog')).toHaveCount(0);

  // Am Rechner liegt über dem Plakat die Schnellauswahl, deshalb über die Adresse.
  await page.goto(`/${await card(page, 'Urlaub in Rom').getAttribute('href')}`);
  await expect(page.getByText('Selbst eingetragen')).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Wo läuft es?' })).toHaveCount(0);
  expect(await designProblems(page)).toEqual([]);
  await page.getByRole('button', { name: 'Angaben ändern' }).click();
  await page.getByRole('dialog').getByLabel('Titel').fill('Rom 2019');
  await page.getByRole('dialog').getByRole('button', { name: 'Speichern' }).click();
  await expect(page.getByRole('heading', { name: 'Rom 2019', level: 1 })).toBeVisible();
  await expect(row(page)).toContainText('4 ★');

  await page.goto('/#/suche?q=rom%202019');
  await expect(row(page)).toContainText('Rom 2019');
  // Später gibt es ihn doch bei TMDB: Alles zieht dorthin um.
  await row(page).click();
  await page.getByRole('button', { name: 'Falscher Titel?' }).click();
  await page.getByRole('dialog').getByRole('searchbox').fill('matrix');
  await expect(page.getByRole('dialog').locator('[data-film="0"]')).toContainText('Matrix');
  await page.getByRole('dialog').locator('[data-film="0"]').click();
  await expect(page.getByRole('heading', { name: 'Matrix', level: 1 })).toBeVisible();
  await expect(row(page)).toContainText('4 ★');
});

test('Eigene Serie mit Staffeln', async ({ page }) => {
  await page.goto('/#/suche?q=puppentheater');
  await expect(page.getByText('Nichts zu „puppentheater“ gefunden.')).toBeVisible();
  await page.getByRole('button', { name: 'Selbst eintragen' }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByLabel('Art').selectOption('Serie');
  await dialog.getByLabel('Staffeln').fill('2');
  await dialog.getByRole('button', { name: 'Weiter' }).click();
  await expect(page.getByRole('heading', { name: 'puppentheater', level: 1 })).toBeVisible();
  await expect(page.getByRole('button', { name: /^Staffel/ })).toHaveCount(2);
  await page.getByRole('button', { name: 'Watchlist' }).click();
  await expect(page.getByRole('button', { name: 'Watchlist' })).toHaveAttribute('aria-pressed', 'true'); // Erst gespeichert, dann weiter.
  await page.goto('/#/?status=watchlist');
  await expect(card(page, 'puppentheater')).toBeVisible();
});
