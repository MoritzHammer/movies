import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';
import { clear, fakePosters, log, row } from './helpers.mjs';

const LETTERBOXD = `http://127.0.0.1:${process.env.TEST_LETTERBOXD_PORT || '4193'}`;
const entries = (request, data) => request.post(`${LETTERBOXD}/entries`, { data });

test.beforeEach(async ({ page, request }) => { await fakePosters(page); await clear(request); await request.delete('/api/letterboxd'); });
test.afterEach(({ request }) => request.delete('/api/letterboxd'));

test('Letterboxd verbinden: Neues kommt ins Tagebuch, Eigenes nicht doppelt', async ({ page, request }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await log(request, { tmdb_id: 949, rating: 9 });
  await entries(request, [{ id: 101, tmdb: 949, day: '2026-01-02', stars: '4.5' }, { id: 102, tmdb: 603, day: '2026-01-05', stars: '3.5' }]);
  await page.goto('/#/settings/werkzeuge?sec=sec-letterboxd');
  const panel = page.locator('#sec-letterboxd');
  const name = panel.getByLabel('Dein Name bei Letterboxd');
  await name.fill('gibtsnicht');
  await panel.getByRole('button', { name: 'Verbinden' }).click();
  await expect(page.getByText('„gibtsnicht“ gibt es bei Letterboxd nicht.')).toBeVisible();
  await expect(name).toHaveValue('gibtsnicht');
  await name.fill('https://letterboxd.com/Moritz/');
  await name.press('Enter');
  await expect(page.getByText('1 neuer Eintrag im Tagebuch.')).toBeVisible();
  await expect(panel).toContainText('Verbunden mit moritz');
  await expect(panel).toContainText('Zuletzt abgeglichen');
  // Die Maus steht noch auf dem Knopf: Erst wenn sein Farbwechsel fertig ist, stimmt der gemessene Kontrast.
  await page.evaluate(() => Promise.allSettled(document.getAnimations().map((a) => a.finished)));
  expect(await designProblems(page)).toEqual([]);

  await page.goto('/#/tagebuch');
  await expect(row(page)).toHaveCount(2);
  await expect(row(page).first()).toContainText('Matrix');
  await expect(row(page).first()).toContainText('3,5 ★');

  await page.goto('/#/settings/werkzeuge?sec=sec-letterboxd');
  await panel.getByRole('button', { name: 'Jetzt abgleichen' }).click();
  await expect(page.getByText('Alles schon im Tagebuch.')).toBeVisible();
  await panel.getByRole('button', { name: 'Trennen' }).click();
  await expect(name).toBeVisible();
  await page.getByRole('button', { name: 'Rückgängig' }).click();
  await expect(panel).toContainText('Verbunden mit moritz');
  await page.goto('/#/tagebuch');
  await expect(row(page)).toHaveCount(2);
});
