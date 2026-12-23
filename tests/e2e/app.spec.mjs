import { expect, test } from '@playwright/test';
import { designProblems, designTests } from '../../kit/design.mjs';

const TRICKY = '<img src=x onerror=alert(1)> Donaudampfschifffahrtselektrizitätenhauptbetriebswerkbauunterbeamtengesellschaft';

test('Eintrag anlegen, bewerten, löschen und zurückholen', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: '+ Eintrag' }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByLabel('Titel').fill(TRICKY);
  await dialog.locator('[data-star="4"]').click();
  await dialog.locator('[data-star="4"]').click();
  await dialog.getByRole('button', { name: 'Speichern' }).click();
  await expect(dialog).toBeHidden();
  const row = page.locator('.list-row').first();
  await expect(row).toContainText(TRICKY);
  await expect(row).toContainText('3,5 ★');

  await row.click();
  await dialog.getByRole('button', { name: 'Löschen' }).click();
  await expect(page.getByText('Noch keine Einträge')).toBeVisible();
  await page.getByRole('button', { name: 'Rückgängig' }).click();
  await expect(page.locator('.list-row')).toHaveCount(1);
});

test('Dialog hält den Fokus und gibt ihn zurück', async ({ page }) => {
  await page.goto('/');
  const add = page.getByRole('button', { name: '+ Eintrag' });
  await add.click();
  await expect(page.getByLabel('Titel')).toBeFocused();
  for (let i = 0; i < 12; i++) {
    await page.keyboard.press('Tab');
    expect(await page.evaluate(() => !!document.activeElement.closest('.modal-dialog'))).toBe(true);
  }
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toBeHidden();
  await expect(add).toBeFocused();
});

test('Dialog hält die Designregeln auf dem kleinen Handy ein', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 640 });
  await page.goto('/');
  await page.getByRole('button', { name: '+ Eintrag' }).click();
  const box = await page.getByRole('dialog').boundingBox();
  expect(box.x >= 0 && box.x + box.width <= 320).toBe(true);
  expect(await designProblems(page)).toEqual([]);
});

test('Späte Antwort überschreibt die neue Ansicht nicht', async ({ page }) => {
  let release;
  const wait = new Promise((r) => { release = r; });
  await page.route('**/api/entries', async (route) => { await wait; await route.continue().catch(() => {}); });
  await page.goto('/#/');
  await page.goto('/#/mehr');
  await expect(page.getByRole('heading', { name: 'Mehr', level: 1 })).toBeVisible();
  release();
  await page.waitForTimeout(300);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Mehr');
});

test('Fehler steht auf der Seite und lässt sich wiederholen', async ({ page }) => {
  await page.route('**/api/entries', (r) => r.fulfill({ status: 500, contentType: 'application/json', body: '{"message":"Kaputt."}' }));
  await page.goto('/');
  await expect(page.getByRole('alert')).toContainText('Kaputt.');
  await page.unroute('**/api/entries');
  await page.getByRole('button', { name: 'Erneut versuchen' }).click();
  await expect(page.locator('.list-row')).toHaveCount(1);
});

test('Abgelaufene Sitzung zeigt das Banner', async ({ page }) => {
  await page.route('**/api/entries', (r) => r.fulfill({ status: 401, contentType: 'application/json', body: '{}' }));
  await page.goto('/');
  await expect(page.getByRole('button', { name: 'Neu anmelden' })).toBeVisible();
});

test('Darstellung bleibt nach dem Neuladen, System folgt dem Gerät', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await page.goto('/#/mehr');
  const night = () => page.evaluate(() => document.documentElement.classList.contains('is-night'));
  await page.getByRole('button', { name: 'Nacht' }).click();
  await page.reload();
  expect(await night()).toBe(true);
  await expect(page.getByRole('button', { name: 'Nacht' })).toHaveAttribute('aria-pressed', 'true');
  await page.getByRole('button', { name: 'System' }).click();
  expect(await night()).toBe(false);
  await page.emulateMedia({ colorScheme: 'dark' });
  await expect.poll(night).toBe(true);
});

test('Offline: Seite und erlaubte Daten bleiben lesbar', async ({ page, context }) => {
  await page.goto('/');
  await page.evaluate(() => navigator.serviceWorker.ready);
  await page.waitForFunction(() => navigator.serviceWorker.controller);
  await page.reload();
  await expect(page.locator('.list-row')).toHaveCount(1);
  await expect.poll(() => page.evaluate(async () => !!(await (await caches.open('kit-data')).match('/api/entries')))).toBe(true);
  await context.setOffline(true);
  await page.reload();
  await expect(page.locator('.list-row')).toHaveCount(1);
  await expect(page.getByText('Offline. Du siehst gespeicherte Daten.')).toBeVisible();
});

test('Nutzerwechsel leert gespeicherte Daten', async ({ page }) => {
  await page.goto('/');
  await page.waitForFunction(() => navigator.serviceWorker.controller);
  await page.reload();
  const cached = () => page.evaluate(async () => (await (await caches.open('kit-data')).keys()).map((r) => new URL(r.url).pathname));
  await expect.poll(cached).toContain('/api/entries');
  await page.evaluate(async () => (await caches.open('kit-data')).put('/__kit_owner', new Response('999')));
  await page.evaluate(() => fetch('/api/gibt-es-nicht'));
  await expect.poll(cached).toEqual(['/__kit_owner']);
});

designTests(test, expect, ['#/', '#/mehr', '#/gibt-es-nicht']);
