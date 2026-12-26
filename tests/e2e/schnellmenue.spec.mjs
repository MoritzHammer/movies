import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';
import { card, clear, fakePosters, log } from './helpers.mjs';

test.beforeEach(async ({ page, request }) => { await fakePosters(page); await clear(request); });

/** Langes Drücken mit echten Berührungen, so wie der Browser sie meldet. */
async function press(page, locator, { ms = 700, move = 0 } = {}) {
  const box = await locator.boundingBox();
  const cdp = await page.context().newCDPSession(page);
  const point = { x: box.x + box.width / 2, y: box.y + box.height / 2 };
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [point] });
  if (move) await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ ...point, y: point.y - move }] });
  await page.waitForTimeout(ms);
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
}

test.describe('Am Handy', () => {
  test.use({ hasTouch: true, isMobile: true, viewport: { width: 390, height: 844 } });

  test('Langes Drücken öffnet das Menü, kurzes die Seite, Wischen nichts', async ({ page, request }) => {
    await log(request, { tmdb_id: 949 });
    await page.goto('/');
    const dialog = page.getByRole('dialog');
    await press(page, card(page, 'Heat'), { move: 40 });
    await expect(dialog).toHaveCount(0);
    await press(page, card(page, 'Heat'));
    await expect(dialog.getByRole('heading', { name: 'Heat' })).toBeVisible();
    await page.waitForTimeout(300);
    await expect(dialog).toBeVisible();
    expect(new URL(page.url()).hash).not.toContain('titel');
    expect(await designProblems(page)).toEqual([]);

    await dialog.locator('[data-star="4"]').tap();
    await expect(dialog.getByRole('button', { name: 'Teilen' })).toBeVisible();
    await dialog.getByRole('button', { name: 'Dialog schließen' }).tap();
    await expect(card(page, 'Heat')).toContainText('4 ★');
    await expect(card(page, 'Heat')).toBeFocused();

    await card(page, 'Heat').tap();
    await expect(page.getByRole('heading', { name: 'Heat', level: 1 })).toBeVisible();
  });
});

test('Rechtsklick: vormerken, Serie anfangen und pausieren, eintragen, teilen', async ({ page, request }) => {
  await request.post('/api/watchlist', { data: { kind: 'serie', tmdb_id: 70523 } });
  await page.goto('/');
  const dialog = page.getByRole('dialog');
  const open = async () => { await page.locator('.wall > li').first().click({ button: 'right' }); await expect(dialog).toBeVisible(); };
  await open();
  await expect(dialog.getByRole('button', { name: 'Teilen' })).toHaveCount(0);
  await dialog.getByRole('button', { name: 'Schaue ich' }).click();
  await dialog.getByRole('button', { name: 'Pausiert' }).click();
  await expect(dialog.getByRole('button', { name: 'Pausiert' })).toHaveAttribute('aria-pressed', 'true');
  await page.keyboard.press('Escape');
  await page.mouse.move(0, 0);
  await expect(card(page, 'Dark')).toContainText('Pausiert');

  await open();
  await dialog.getByRole('button', { name: 'Gesehen', exact: true }).click();
  await dialog.last().locator('[data-star="5"]').click();
  await dialog.last().getByRole('button', { name: 'Speichern', exact: true }).click();
  await expect(dialog).toHaveCount(1);
  await expect(dialog.getByRole('button', { name: 'Teilen' })).toBeVisible();
  await dialog.getByRole('button', { name: 'Teilen' }).click();
  await expect(dialog.last().getByRole('img')).toBeVisible();
  await page.keyboard.press('Escape');
  // „Rückgängig“ geht auch noch, wenn das Menü zu ist.
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
  await page.getByRole('button', { name: 'Rückgängig' }).click();
  await expect.poll(async () => (await (await request.get('/api/diary')).json()).length).toBe(0);
  await expect(page.locator('.wall > li')).toHaveCount(1);

  await open();
  await dialog.getByRole('link', { name: 'Zur Seite' }).click();
  await expect(page.getByRole('heading', { name: 'Dark', level: 1 })).toBeVisible();
  await expect(dialog).toHaveCount(0);
});
