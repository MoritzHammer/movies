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
  await page.waitForTimeout(200); // So lange zählt das Loslassen noch nicht als Tipp.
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

  /** Drückt lange, prüft den Titel im Menü und schließt es wieder. */
  async function opens(page, locator, title) {
    const { hash } = new URL(page.url());
    await press(page, locator);
    const menu = page.getByRole('dialog', { name: title, exact: true });
    await expect(menu).toBeVisible();
    expect(new URL(page.url()).hash).toBe(hash);
    await menu.getByRole('button', { name: 'Dialog schließen' }).tap();
    await expect(menu).toHaveCount(0);
  }

  test('Auch wo ein Plakat ein Knopf ist oder gar nicht antippbar', async ({ page, request }) => {
    await log(request, { tmdb_id: 949, rating: 9 });
    await page.goto('/#/suche?q=heat');
    await opens(page, page.locator('[data-film="0"]'), 'Heat');

    await page.goto('/#/tierlist?jahr=2026');
    await opens(page, page.locator('.tier-film'), 'Heat');
    await expect(page.locator('.tier-film')).toHaveAttribute('aria-pressed', 'false');

    await page.goto('/#/top?jahr=2026&art=film');
    await opens(page, page.locator('[data-add]'), 'Heat');
    await expect(page.locator('[data-add]')).toHaveCount(1);

    // Auf der eigenen Seite braucht es keinen Weg dorthin.
    await page.goto('/#/titel/film/949');
    await press(page, page.locator('.title-poster .poster'));
    await expect(page.getByRole('dialog', { name: 'Heat' }).getByRole('button', { name: 'Teilen' })).toBeVisible();
    await expect(page.getByRole('dialog').getByRole('link', { name: 'Zur Seite' })).toHaveCount(0);
    expect(await designProblems(page)).toEqual([]);
  });

  test('Im Filmsucher zählt langes Drücken nicht als Stimme', async ({ page, request }) => {
    await request.post('/api/watchlist', { data: { kind: 'film', tmdb_id: 949 } });
    await page.goto('/#/entdecken');
    await page.getByRole('button', { name: 'Finde Film' }).tap();
    await page.getByRole('button', { name: 'Auch kaufen' }).tap();
    await page.getByRole('button', { name: 'Vorschläge holen' }).tap();
    const card = page.locator('.swipe-card');
    await opens(page, card.locator('.poster'), await card.getAttribute('aria-label'));
    await expect(page.getByText(/^1 von \d+$/)).toBeVisible();
  });

  test('In einem Dialog: Er bleibt offen, die Seite darunter ist danach auf dem neuen Stand', async ({ page }) => {
    await page.goto('/');
    await page.getByRole('button', { name: '+ Film' }).tap();
    const search = page.getByRole('dialog', { name: 'Film oder Serie' });
    await search.getByRole('searchbox').fill('heat');
    await press(page, search.locator('[data-film="0"]'));
    const menu = page.getByRole('dialog', { name: 'Heat', exact: true });
    await menu.locator('[data-star="4"]').tap();
    await expect(menu.getByRole('button', { name: 'Teilen' })).toBeVisible();
    await menu.getByRole('button', { name: 'Dialog schließen' }).tap();
    await expect(search.getByRole('searchbox')).toHaveValue('heat');
    await expect(card(page, 'Heat')).toHaveCount(0);
    await search.getByRole('button', { name: 'Dialog schließen' }).tap();
    await expect(card(page, 'Heat')).toContainText('4 ★');

    await page.getByRole('button', { name: '+ Film' }).tap();
    await search.getByRole('searchbox').fill('heat');
    await press(page, search.locator('[data-film="0"]'));
    await menu.getByRole('link', { name: 'Zur Seite' }).tap();
    await expect(page.getByRole('heading', { name: 'Heat', level: 1 })).toBeVisible();
    await expect(page.getByRole('dialog')).toHaveCount(0);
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

test('Jedes Plakat kennt seinen Titel', async ({ page, request }) => {
  await log(request, { tmdb_id: 949, rating: 9 });
  await log(request, { tmdb_id: 603 });
  await log(request, { kind: 'serie', tmdb_id: 70523, rating: 8 });
  await log(request, { kind: 'serie', tmdb_id: 70523, season: 1 });
  for (const tmdb_id of [78, 990]) await request.post('/api/watchlist', { data: { kind: 'film', tmdb_id } });
  const year = new Date().getFullYear(); // Jahreslisten gibt es nur ab heute.
  await request.put(`/api/year-list/${year}/film/78`);
  for (const [path, place] of [['', '.wall'], ['tagebuch', '.list'], ['suche?q=heat', '.list'], ['entdecken', '.wall'], ['heute', '.tonight'], ['titel/film/949', '.title-poster'],
    ['tierlist?jahr=2026', '.tier-board'], ['top?jahr=2026&art=film', '.wall'], ['bewertungen', '.wall'], ['aufraeumen', '.tidy'], ['starts', '#main'], ['neu', '#main'], [`jahr?jahr=${year}`, '#main']]) {
    await page.goto(`/#/${path}`);
    await expect(page.locator(`${place} .poster`).first(), path).toBeVisible();
    // Fotos von Personen sind keine Plakate, sie haben keinen data-title.
    const wrong = await page.locator('.poster[data-title]').evaluateAll((all) => all.filter((el) => !/^(film|serie)\/-?\d+$/.test(el.dataset.quick)).map((el) => el.outerHTML));
    expect(wrong, path).toEqual([]);
  }
});
