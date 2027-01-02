import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';
import { clear, fakePosters, log } from './helpers.mjs';

const LETTERBOXD = `http://127.0.0.1:${process.env.TEST_LETTERBOXD_PORT || '4193'}`;
const PEOPLE = '/api/letterboxd/people';
const entries = (request, name, data) => request.post(`${LETTERBOXD}/entries/${name}`, { data });
const forget = async (request) => { for (const p of await (await request.get(PEOPLE)).json()) await request.delete(`${PEOPLE}/${p.username}`); };

test.beforeEach(async ({ page, request }) => { await fakePosters(page); await clear(request); await forget(request); });
test.afterEach(async ({ request }) => { await forget(request); await entries(request, 'moritz', []); });

test('Leute eintragen, ihre Bewertungen stehen bei Entdecken', async ({ page, request }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await log(request, { tmdb_id: 949, rating: 9 });
  await entries(request, 'anna', [{ id: 201, tmdb: 949, day: '2026-01-02', stars: '4.5' }, { id: 202, tmdb: 603, day: '2026-01-05', stars: '3.5' }, { id: 203, tmdb: 550, day: '2026-01-06' }]);
  await entries(request, 'moritz', [{ id: 204, tmdb: 949, day: '2026-01-07', stars: '2.0' }]);
  const area = page.getByRole('region', { name: 'Von Letterboxd', exact: true });
  await page.goto('/#/entdecken');
  await area.getByRole('link', { name: 'Leute eintragen' }).click();

  const panel = page.locator('#sec-letterboxd-leute');
  const names = panel.getByLabel('Namen oder Links zu Profilen');
  await names.fill('https://letterboxd.com/Anna/\nmoritz, gibtsnicht');
  await panel.getByRole('button', { name: 'Hinzufügen' }).click();
  await expect(page.getByText('2 Personen hinzugefügt. Nicht gefunden: gibtsnicht.')).toBeVisible();
  // Was nicht gefunden wurde, bleibt zum Verbessern stehen.
  await expect(names).toHaveValue('gibtsnicht');
  await expect(panel.locator('.list-row')).toHaveCount(2);
  await page.evaluate(() => Promise.allSettled(document.getAnimations().map((a) => a.finished)));
  expect(await designProblems(page)).toEqual([]);

  await page.goto('/#/entdecken');
  const cards = area.locator('.wall a');
  // Ein Film steht einmal da, mit allen Bewertungen, der zuletzt bewertete zuerst. Ohne Sterne fehlt er.
  await expect(cards).toHaveCount(2);
  await expect(cards.first()).toContainText('Heat');
  await expect(cards.first()).toContainText('Moritz 2 ★');
  await expect(cards.first()).toContainText('Anna 4,5 ★');
  await expect(cards.first()).toContainText('Du 4,5 ★');
  await expect(cards.nth(1)).toContainText('Anna 3,5 ★');
  for (const width of [320, 390, 1280]) {
    await page.setViewportSize({ width, height: 844 });
    expect(await designProblems(page)).toEqual([]);
  }

  await area.getByRole('link', { name: 'Leute verwalten' }).click();
  await panel.getByRole('button', { name: 'Moritz entfernen' }).click();
  await expect(panel.locator('.list-row')).toHaveCount(1);
  await page.getByRole('button', { name: 'Rückgängig' }).click();
  await expect(panel.locator('.list-row')).toHaveCount(2);
});
