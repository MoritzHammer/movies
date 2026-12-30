import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';
import { NO_WORKER, clear, fakePosters, log } from './helpers.mjs';

const NOW = new Date().getFullYear();
const NEXT = NOW + 1;
const plan = (request, year, tmdb_id, kind = 'film') => request.put(`/api/year-list/${year}/${kind}/${tmdb_id}`);
const list = (request, tmdb_id) => request.post('/api/watchlist', { data: { kind: 'film', tmdb_id } });
const names = (page) => page.locator('#main .wall a > .visually-hidden').allTextContents();
const button = (page, name) => page.getByRole('button', { name, exact: true });
const undo = (page, text) => page.locator('.toast', { hasText: text }).getByRole('button', { name: 'Rückgängig' });

test.beforeEach(async ({ page, request }) => { await fakePosters(page); await clear(request); });
test.afterAll(({ request }) => clear(request));

test('Mehrere Titel hinzufügen, zurücknehmen, entfernen und Jahr wechseln', async ({ page, request }) => {
  await list(request, 949);
  await list(request, 78);
  await page.goto('/#/?status=watchlist');
  await page.getByRole('link', { name: /^Watchlist 20\d\d$/ }).click();
  await page.getByLabel('Jahr', { exact: true }).selectOption(`${NEXT}`);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(`Watchlist ${NEXT}`);
  await expect(page.getByText(`Noch nichts für ${NEXT} geplant`)).toBeVisible();

  await button(page, 'Titel hinzufügen').click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByText('Von deiner Watchlist')).toBeVisible();
  await dialog.getByRole('button', { name: /^Heat/ }).click();
  await expect(dialog.getByRole('button', { name: /^Heat/ })).toContainText('Dabei');
  await dialog.getByRole('searchbox').fill('matrix');
  await dialog.locator('[data-film="0"]').filter({ hasText: 'Matrix' }).click();
  await expect.poll(() => names(page)).toEqual(['Heat', 'Matrix']);
  // Neues steht auch auf der normalen Watchlist, „Rückgängig“ nimmt es von beiden.
  const listed = async () => (await (await request.get('/api/watchlist')).json()).map((f) => f.tmdb_id).sort((a, b) => a - b);
  expect(await listed()).toEqual([78, 603, 949]);
  await undo(page, 'Matrix').click();
  await expect.poll(() => names(page)).toEqual(['Heat']);
  expect(await listed()).toEqual([78, 949]);
  await page.keyboard.press('Escape');
  await expect(button(page, 'Titel hinzufügen')).toBeFocused();

  await button(page, 'Ändern').click();
  await button(page, 'Heat entfernen').click();
  await expect(dialog.getByText('Die Liste ist leer.')).toBeVisible();
  await undo(page, 'entfernt').click();
  await expect.poll(() => names(page)).toEqual(['Heat']);
  await page.keyboard.press('Escape');

  await page.getByLabel('Jahr', { exact: true }).selectOption(`${NOW}`);
  await expect(page.getByText(`Noch nichts für ${NOW} geplant`)).toBeVisible();
  await page.goto(`/#/jahr?jahr=${NEXT}`);
  await page.reload();
  await expect.poll(() => names(page)).toEqual(['Heat']);
  expect(await (await request.get('/api/export/movies.csv')).text()).toContain(`Watchlist ${NEXT},film,Heat`);
});

test('Auf der Titelseite vormerken, Gesehenes ist abgehakt', async ({ page, request }) => {
  await page.goto('/#/titel/film/949');
  await page.getByText('Planen', { exact: true }).click();
  await button(page, `${NOW}`).click();
  await expect(button(page, `${NOW}`)).toHaveAttribute('aria-pressed', 'true');
  await expect(button(page, `${NOW}`)).toBeFocused();
  await expect(button(page, 'Watchlist')).toHaveAttribute('aria-pressed', 'true');
  await expect(button(page, `${NEXT}`)).toHaveAttribute('aria-pressed', 'false');
  await plan(request, NOW, 603);
  await plan(request, NOW, 1396, 'serie');
  await log(request, { tmdb_id: 949, rating: 9, watched_on: `${NOW}-01-01` });
  await log(request, { kind: 'serie', tmdb_id: 1396, season: 2, watched_on: `${NOW}-01-01` });

  await page.goto(`/#/jahr?jahr=${NOW}`);
  await expect(page.getByText('1 von 3 gesehen')).toBeVisible();
  await expect.poll(() => names(page)).toEqual(['Matrix', 'Breaking Bad', 'Heat']);
  await expect(page.locator('.wall a', { hasText: 'Breaking Bad' })).toContainText('Staffel 2 gesehen');
  await expect(page.locator('.wall a', { hasText: 'Heat' })).toContainText('4,5');

  await page.goto('/#/titel/film/603');
  await page.getByText('Planen', { exact: true }).click();
  await button(page, `${NOW}`).click();
  await expect(button(page, `${NOW}`)).toHaveAttribute('aria-pressed', 'false');
  await page.goBack();
  await expect(page.getByText('1 von 2 gesehen')).toBeVisible();
});

test('Volle Seite und Dialoge halten die Designregeln ein', async ({ page, request }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  for (const id of [949, 603, 348, 78, 335984, 582, 832, 19]) await plan(request, NEXT, id);
  await plan(request, NEXT, 1396, 'serie');
  await list(request, 129);
  for (const [width, height] of [[320, 640], [390, 844], [1440, 900]]) {
    await page.setViewportSize({ width, height });
    await page.goto(`/#/jahr?jahr=${NEXT}`);
    await page.reload();
    await expect(page.getByText('0 von 9 gesehen')).toBeVisible();
    expect(await designProblems(page), `bei ${width}`).toEqual([]);
    for (const name of ['Titel hinzufügen', 'Ändern']) {
      await button(page, name).click();
      await expect(page.getByRole('dialog').locator('.list-row').first()).toBeVisible();
      expect(await designProblems(page), `${name} bei ${width}`).toEqual([]);
      await page.keyboard.press('Escape');
    }
  }
});

test.describe(() => {
  test.use(NO_WORKER);
  test('Schlägt das Hinzufügen fehl, bleibt die Liste und man kann es noch einmal versuchen', async ({ page, request }) => {
    await list(request, 949);
    await page.route('**/api/year-list/**', (r) => r.fulfill({ status: 500, contentType: 'application/json', body: '{"message":"Kaputt."}' }));
    await page.goto(`/#/jahr?jahr=${NEXT}`);
    await button(page, 'Titel hinzufügen').click();
    const heat = page.getByRole('dialog').getByRole('button', { name: /^Heat/ });
    await heat.click();
    await expect(page.locator('.toast--error')).toContainText('Kaputt.');
    await page.unroute('**/api/year-list/**');
    await heat.click();
    await expect(heat).toContainText('Dabei');
  });
});
