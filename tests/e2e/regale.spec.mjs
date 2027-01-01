import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';

import { clear, fakePosters, log } from './helpers.mjs';

const unshare = async (request) => { for (const { id } of await (await request.get('/api/shares')).json()) await request.delete(`/api/shares/${id}`); };

test.beforeEach(async ({ page, request }) => { await fakePosters(page); await clear(request); await unshare(request); });
test.afterAll(async ({ request }) => { await unshare(request); await clear(request); });

test('Jahr vom Tagebuch aus teilen, öffentlich ansehen, zurückziehen', async ({ page, request, browser, context, baseURL }) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await log(request, { tmdb_id: 949, rating: 10, note: 'Geheime Notiz' });
  await log(request, { kind: 'serie', tmdb_id: 1396, season: 2, rating: 7, watched_on: '2026-02-02' });
  await log(request, { tmdb_id: 603, watched_on: '2025-02-02' });
  await page.goto('/#/tagebuch');
  await page.getByRole('link', { name: 'Regale teilen' }).click();
  await expect(page.locator('#back')).toContainText('Tagebuch');
  await page.getByRole('link', { name: /Gesehen 2026.*2 Titel/ }).click();
  await expect(page.locator('#back')).toBeHidden();
  await expect(page.getByRole('option')).toHaveCount(2);

  await page.getByRole('button', { name: 'Als Poster' }).click();
  const poster = page.getByRole('dialog', { name: 'Als Poster' });
  await poster.getByLabel('Format').selectOption('a4');
  const sheet = poster.getByRole('img', { name: 'Vorschau des Posters' });
  await expect.poll(() => sheet.evaluate((img) => img.naturalWidth)).toBeGreaterThan(0);
  const [file] = await Promise.all([page.waitForEvent('download'), poster.getByRole('button', { name: 'Poster sichern' }).click()]);
  expect(file.suggestedFilename()).toBe('poster-gesehen-2026.pdf');
  await poster.getByRole('button', { name: 'Dialog schließen' }).click();

  await page.getByRole('button', { name: 'Öffentlich teilen' }).click();
  await expect(page.getByRole('button', { name: 'Link verschicken' })).toBeVisible();
  const url = await page.evaluate(() => navigator.clipboard.readText());
  expect(url.startsWith(`${baseURL}/ext/regal/`)).toBe(true);

  const guest = await browser.newPage({ viewport: { width: 390, height: 844 } });
  const problems = [];
  guest.on('console', (m) => { if (m.type() === 'error') problems.push(m.text()); });
  await fakePosters(guest);
  await guest.goto(url);
  await expect(guest.locator('.spine--dvd')).toHaveCount(2);
  await expect(guest).toHaveTitle(/: Gesehen 2026$/);
  await guest.locator('.spine-text', { hasText: /^Heat$/i }).click();
  await expect(guest.locator('.shelf-pick')).toContainText('170 Minuten · 1995');
  await expect(guest.locator('.shelf-pick img')).toHaveAttribute('src', 'https://image.tmdb.org/t/p/w342/949.jpg');
  await expect(guest.getByRole('option', { name: /Breaking Bad S2.*Staffel 2, 2008/ })).toHaveCount(1);
  await expect(guest.locator('body')).not.toContainText('Geheime');
  expect(await designProblems(guest)).toEqual([]);
  expect(problems).toEqual([]);

  // Auch in der App selbst, am Speicher für offline vorbei.
  await page.evaluate(() => navigator.serviceWorker.ready);
  await page.goto(url);
  await expect(page.getByRole('option')).toHaveCount(2);

  await page.goto('/#/teilen');
  await page.getByRole('link', { name: /Gesehen 2026.*Geteilt/ }).first().click();
  await page.getByRole('button', { name: 'Nicht mehr teilen' }).click();
  await page.getByRole('alertdialog').getByRole('button', { name: 'Nicht mehr teilen' }).click();
  await expect(page.getByRole('button', { name: 'Öffentlich teilen' })).toBeVisible();
  expect((await guest.goto(url)).status()).toBe(404);
  await guest.close();
});

test('Gefiltertes Tagebuch führt gleich zum Jahr, ohne Einträge gibt es nichts zu teilen', async ({ page, request }) => {
  await page.goto('/#/teilen');
  await expect(page.getByText('Noch nichts zu teilen')).toBeVisible();
  await log(request, { tmdb_id: 949 });
  await page.goto('/#/tagebuch?jahr=2026');
  await page.getByRole('link', { name: '2026 teilen' }).click();
  await expect(page.getByRole('option')).toHaveCount(1);
});
