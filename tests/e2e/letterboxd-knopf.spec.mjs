import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';
import { card, clear, fakePosters, log, pick, row } from './helpers.mjs';

test.beforeEach(async ({ page, request }) => { await fakePosters(page); await clear(request); });

/** Adressen, die sich nicht in Chromium öffnen lassen, sieht der Test über das Modul selbst. */
const url = (page, film, entry) => page.evaluate(async ([f, e]) => (await import('/js/log-letterboxd.js')).letterboxdUrl(f, e), [film, entry]);

test('Am Rechner speichert „Speichern + Letterboxd“ und öffnet die Filmseite', async ({ page, context, request }) => {
  await context.route('https://letterboxd.com/**', (r) => r.fulfill({ contentType: 'text/html', body: 'Letterboxd' }));
  await page.goto('/');
  const dialog = await pick(page, 'heat');
  await dialog.locator('[data-star="4"]').click();
  let opened = context.waitForEvent('page');
  await dialog.getByRole('button', { name: 'Speichern + Letterboxd' }).click();
  await expect(await opened).toHaveURL('https://letterboxd.com/tmdb/949/');
  await expect(card(page, 'Heat')).toContainText('4 ★');
  await card(page, 'Heat').click();
  opened = context.waitForEvent('page');
  await page.getByRole('button', { name: 'In Letterboxd eintragen' }).click();
  await expect(await opened).toHaveURL('https://letterboxd.com/tmdb/949/');
  expect(await (await request.get('/api/diary')).json()).toHaveLength(1);
});

test('Enter speichert nur, Serien haben keinen Knopf', async ({ page, context, request }) => {
  await page.goto('/');
  const dialog = await pick(page, 'heat');
  await dialog.getByLabel('Notiz').press('Enter');
  await expect(card(page, 'Heat')).toBeVisible();
  // Das Fenster käme erst nach dem Speichern, deshalb kurz warten.
  await page.waitForTimeout(1000);
  expect(context.pages()).toHaveLength(1);
  await expect((await pick(page, 'dark')).getByRole('button', { name: /Letterboxd/ })).toHaveCount(0);
  await log(request, { kind: 'serie', tmdb_id: 70523 });
  await page.goto('/#/titel/serie/70523');
  await page.reload();
  await expect(row(page).first()).toBeVisible();
  await expect(page.getByRole('button', { name: /Letterboxd/ })).toHaveCount(0);
});

test.describe('iPhone', () => {
  test.use({ userAgent: 'Mozilla/5.0 (iPhone; CPU iPhone OS 19_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/19.0 Mobile/15E148 Safari/604.1', viewport: { width: 320, height: 640 } });

  test('Titel, Tag und Sterne sind ausgefüllt, die Notiz bleibt hier', async ({ page }) => {
    await page.goto('/');
    const film = { tmdb_id: 603, title: 'Matrix', original_title: 'Tom & Jerry: The Movie', viewings: [{ watched_on: '2020-01-02' }, { watched_on: '2026-01-02' }] };
    expect(await url(page, film, { watched_on: '2026-01-02', rating: 9, note: 'geheim' }))
      .toBe('letterboxd://x-callback-url/log?name=Tom%20%26%20Jerry%3A%20The%20Movie&date=2026-01-02&rating=4.5&rewatch=true');
    expect(await url(page, film, { watched_on: '2020-01-02', rating: null })).toBe('letterboxd://x-callback-url/log?name=Tom%20%26%20Jerry%3A%20The%20Movie&date=2020-01-02');
    await pick(page, 'heat');
    expect(await designProblems(page)).toEqual([]);
  });
});
