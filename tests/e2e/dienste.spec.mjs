import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';
import { card, clear, fakePosters } from './helpers.mjs';

test.beforeEach(async ({ page, request }) => {
  await fakePosters(page);
  await clear(request);
  for (const tmdb_id of [949, 603]) await request.post('/api/watchlist', { data: { kind: 'film', tmdb_id } });
});

const service = (page, name) => page.locator('.service').filter({ has: page.getByText(name, { exact: true }) });

test('Dienste wählen, danach zeigt die Watchlist nur, was dort läuft', async ({ page }) => {
  await page.goto('/#/?status=watchlist');
  await page.getByRole('link', { name: 'Meine Dienste wählen' }).click();
  // Die Fassung mit Werbung ist derselbe Dienst, Läden stehen nicht da.
  await expect(service(page, 'Netflix')).toHaveCount(1);
  await expect(page.getByText('Amazon Video', { exact: true })).toHaveCount(0);
  await service(page, 'Netflix').click();
  await expect(service(page, 'Netflix')).toBeFocused();
  await page.getByLabel('Nicht dabei?').fill('magenta');
  const saved = page.waitForResponse((r) => r.request().method() === 'PUT' && r.request().postData().includes('178'));
  await service(page, 'MagentaTV').click();
  await saved;
  // Aus der Suche rutscht er nach oben zu den anderen und bleibt dort auch nach dem Abwählen.
  const top = page.locator('[data-first] .service').filter({ hasText: 'MagentaTV' });
  await expect(top).toHaveAttribute('aria-pressed', 'true');
  await expect(top).toBeFocused();
  await expect(page.getByLabel('Nicht dabei?')).toHaveValue('');
  await expect(page.locator('[data-found] .service')).toHaveCount(0);
  await expect(service(page, 'Netflix')).toContainText('Abo');
  await expect(service(page, 'ARD Mediathek')).toContainText('Gratis');
  await expect(service(page, 'IPTV')).toHaveText('IPTV');
  // Was nichts kostet, steht für sich da, egal wie weit hinten TMDB es führt.
  const free = page.locator('[data-first] > div').filter({ has: page.getByRole('heading', { name: 'Gratis' }) });
  await expect(free.locator('.service > span > span')).toHaveText(['RTL+', 'ARD Mediathek', 'ZDF', 'Arte', 'Pluto TV']);
  await free.getByRole('button', { name: '1 weiterer Gratis-Dienst' }).click();
  await expect(service(page, 'Netzkino')).toBeFocused();
  await expect(free.getByRole('button', { name: /weitere/ })).toHaveCount(0);
  expect(await designProblems(page)).toEqual([]);
  await page.reload();
  await expect(service(page, 'MagentaTV')).toHaveAttribute('aria-pressed', 'true');

  await page.getByRole('link', { name: 'Zur Watchlist' }).click();
  await expect(card(page)).toHaveCount(1);
  await expect(card(page, 'Heat')).toContainText('Läuft bei Netflix');
  const only = page.getByRole('button', { name: 'Nur meine Dienste' });
  await expect(only).toHaveAttribute('aria-pressed', 'true');
  for (const [width, height] of [[320, 640], [1440, 900]]) {
    await page.setViewportSize({ width, height });
    expect(await designProblems(page)).toEqual([]);
  }
  await only.click();
  await expect(only).toBeFocused();
  await expect(card(page)).toHaveCount(2);
  await only.click();
  await card(page, 'Heat').click();
  await page.goBack();
  await expect(only).toHaveAttribute('aria-pressed', 'true');
  await expect(card(page)).toHaveCount(1);
});

test('Zufallstipp hält sich an die Dienste', async ({ page, request }) => {
  await request.put('/api/streaming/services', { data: { ids: [8] } });
  await request.post('/api/watchlist', { data: { kind: 'serie', tmdb_id: 1396 } });
  await page.goto('/#/?status=watchlist&dienste=1');
  await expect(card(page)).toHaveCount(2);
  await page.getByRole('button', { name: 'Zufallstipp' }).click();
  const dialog = page.getByRole('dialog');
  for (let i = 0; i < 5; i++) {
    await expect(dialog).toContainText('Läuft bei Netflix');
    await dialog.getByRole('button', { name: 'Noch einmal' }).click();
  }
});

test('Läuft nichts davon, steht das da', async ({ page, request }) => {
  await request.put('/api/streaming/services', { data: { ids: [337] } });
  await page.goto('/#/?status=watchlist&dienste=1');
  await expect(page.getByText('Gerade läuft nichts davon')).toBeVisible();
});

test('IPTV: Watchlist und Titelseite zeigen, was der Anbieter hat', async ({ page, request }) => {
  await request.post('/api/watchlist', { data: { kind: 'serie', tmdb_id: 70523 } });
  await page.goto('/#/dienste');
  await expect(page.getByText(/^IPTV: 2 Filme und 1 Serie, Stand/)).toBeVisible();
  const saved = page.waitForResponse((r) => r.request().method() === 'PUT');
  await service(page, 'IPTV').click();
  await saved;
  expect(await designProblems(page)).toEqual([]);
  await page.getByRole('link', { name: 'Zur Watchlist' }).click();
  await expect(card(page)).toHaveCount(2);
  await expect(card(page, 'Heat')).toContainText('Läuft bei IPTV');
  await expect(card(page, 'Dark')).toContainText('Läuft bei IPTV');
  await page.goto('/#/titel/film/949');
  await expect(page.getByText('Bei deinem IPTV')).toBeVisible();
  expect(await designProblems(page)).toEqual([]);
  await page.goto('/#/titel/film/603');
  await expect(page.getByRole('heading', { name: 'Wo läuft es?' })).toBeVisible();
  await expect(page.getByText('Bei deinem IPTV')).toHaveCount(0);
});
