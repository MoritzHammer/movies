import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';
import { NO_WORKER, clear, fakePosters } from './helpers.mjs';

test.beforeEach(async ({ page, request }) => { await fakePosters(page); await clear(request); });

const films = (page) => page.locator('.tonight-film');
const choose = (page, group, name) => page.getByRole('group', { name: group }).getByRole('button', { name, exact: true }).click();
const TIME = 'Wie viel Zeit habt ihr?';
const MOOD = 'Worauf habt ihr Lust?';
const later = (request, tmdb_id, kind = 'film', more = {}) => request.post('/api/watchlist', { data: { kind, tmdb_id, ...more } });

test('Drei Titel der Watchlist, die bei den eigenen Diensten laufen, nach Zeit und Lust', async ({ page, request }) => {
  await later(request, 949); // 170 Minuten, läuft bei Netflix
  await later(request, 603); // läuft nirgends
  await later(request, 1396, 'serie'); // 47 Minuten je Folge
  await later(request, 70523, 'serie'); // ohne Laufzeit und Genre
  await later(request, 991, 'serie', { started: true }); // schon angefangen
  await request.put('/api/streaming/services', { data: { ids: [8] } });
  await page.goto('/#/entdecken');
  await page.getByRole('region', { name: 'Was schauen wir heute?' }).getByRole('link', { name: 'Drei Tipps nach Zeit' }).click();
  await expect(films(page)).toHaveCount(3);
  await expect(films(page).filter({ hasText: 'Heat' })).toContainText('Läuft bei Netflix');
  await expect(page.getByRole('button', { name: 'Andere Vorschläge' })).toHaveCount(0);

  await choose(page, TIME, '90 Min.');
  await expect(films(page)).toHaveCount(1);
  await expect(films(page)).toContainText('Breaking Bad');
  await expect(page.getByText('Ein Titel fehlt hier, weil die Laufzeit nicht bekannt ist.')).toBeVisible();
  await choose(page, MOOD, 'Spannung');
  await films(page).click();
  await expect(page.getByRole('heading', { name: 'Breaking Bad', level: 1 })).toBeVisible();
  await page.locator('#back a').click();
  await expect(page.getByRole('group', { name: TIME }).getByRole('button', { name: '90 Min.' })).toHaveAttribute('aria-pressed', 'true');
  await expect(films(page)).toHaveCount(1);

  await choose(page, TIME, '45 Min.');
  await expect(page.getByText('Dazu passt gerade nichts')).toBeVisible();
  await page.getByRole('button', { name: 'Auswahl zurücksetzen' }).click();
  await expect(films(page)).toHaveCount(3);
  await expect(page.locator('#back a')).toHaveText('← Entdecken');
});

test('Ohne Dienste zählt die ganze Watchlist, „Andere Vorschläge“ bringt erst die übrigen', async ({ page, request }) => {
  for (const id of [990, 1000, 1001, 1002, 1003, 1004, 1005]) await later(request, id);
  await page.goto('/#/?status=watchlist');
  await page.getByRole('button', { name: 'Zufallstipp' }).click();
  expect(await designProblems(page)).toEqual([]);
  await page.getByRole('link', { name: 'Nach Zeit und Lust auswählen' }).click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(films(page)).toHaveCount(3);
  await expect(page.getByRole('link', { name: 'Wähle deine Dienste' })).toBeVisible();
  const titles = () => films(page).locator('strong').allTextContents();
  const first = await titles();
  await page.getByRole('button', { name: 'Andere Vorschläge' }).click();
  await expect(page.getByRole('button', { name: 'Andere Vorschläge' })).toBeFocused();
  const both = [...first, ...await titles()];
  expect(new Set(both).size).toBe(6);
  // „Morgenland“ erscheint erst 2099.
  expect(both).not.toContain('Morgenland');
  // Gesehenes verschwindet, der Rest bleibt stehen.
  const now = await titles();
  await films(page).first().click();
  await expect(page.getByRole('heading', { name: now[0], level: 1 })).toBeVisible();
  const { tmdb_id } = (await (await request.get('/api/watchlist')).json()).find((f) => f.title === now[0]);
  await request.post('/api/diary', { data: { kind: 'film', tmdb_id, watched_on: '2026-01-02' } });
  await page.goBack();
  await expect(films(page)).toHaveCount(3);
  const after = await titles();
  expect(after).toEqual(expect.arrayContaining(now.slice(1)));
  expect(after).not.toContain(now[0]);
});

test('Leere Watchlist und nichts bei den Diensten', async ({ page, request }) => {
  await page.goto('/#/heute');
  await expect(page.getByText('Noch nichts vorgemerkt')).toBeVisible();
  await later(request, 603);
  await request.put('/api/streaming/services', { data: { ids: [8] } });
  await page.reload();
  await expect(page.getByText('Gerade läuft nichts davon')).toBeVisible();
  await expect(page.locator('#main').getByRole('link', { name: 'Meine Dienste' })).toBeVisible();
});

// Andere Titel als auf der Watchlist im Import: Was hier gelöscht wird, käme dort nicht zurück.
test('Mit Vorschlägen gelten die Designregeln', async ({ page, request }) => {
  for (const [id, kind] of [[949], [1], [1396, 'serie'], [582], [603]]) await later(request, id, kind);
  for (const width of [320, 390, 1280]) {
    await page.setViewportSize({ width, height: 800 });
    await page.goto('/#/heute?zeit=');
    await page.reload();
    await expect(films(page)).toHaveCount(3);
    await expect.poll(() => page.evaluate(() => document.getAnimations().length)).toBe(0);
    expect(await designProblems(page)).toEqual([]);
  }
});

test.describe(() => {
  test.use(NO_WORKER);
  test('Lädt nichts, steht der Grund da', async ({ page }) => {
    await page.route('**/api/watchlist', (r) => r.fulfill({ status: 502, contentType: 'application/json', body: '{"message":"Gerade nicht erreichbar."}' }));
    await page.goto('/#/heute');
    await expect(page.locator('#main')).toContainText('Gerade nicht erreichbar.');
  });
});
