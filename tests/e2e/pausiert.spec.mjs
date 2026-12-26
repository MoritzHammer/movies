import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';
import { card, clear, fakePosters, log } from './helpers.mjs';

test.beforeEach(async ({ page, request }) => { await fakePosters(page); await clear(request); });

test('Serie pausieren, abbrechen und wieder aufnehmen', async ({ page, request }) => {
  const DARK = { kind: 'serie', tmdb_id: 70523 };
  await log(request, { ...DARK, season: 1 });
  await request.post('/api/watchlist', { data: { ...DARK, started: true } });
  await page.goto('/#/titel/serie/70523');
  const rest = (name) => page.getByRole('group', { name: 'Schaust du nicht weiter?' }).getByRole('button', { name });
  await rest('Pausiert').click();
  await expect(rest('Pausiert')).toHaveAttribute('aria-pressed', 'true');
  await expect(rest('Pausiert')).toBeFocused();
  await expect(page.getByRole('button', { name: 'Schaue ich' })).toHaveAttribute('aria-pressed', 'false');
  await page.setViewportSize({ width: 320, height: 640 });
  expect(await designProblems(page)).toEqual([]);

  await page.goto('/#/?status=laeuft');
  await expect(page.getByText('Du schaust gerade keine Serie')).toBeVisible();
  await page.getByRole('button', { name: '1 pausiert' }).click();
  await expect(card(page, 'Dark')).toContainText('Pausiert');
  await page.goto('/#/titel/serie/70523');
  await rest('Abgebrochen').click();
  await expect(rest('Abgebrochen')).toHaveAttribute('aria-pressed', 'true');
  await page.goto('/');
  await expect(card(page, 'Dark')).toContainText('Abgebrochen');
  // Staffel 3 ist neu, von Abgebrochenem will man das nicht wissen.
  await expect(page.locator('.news-hint')).toHaveCount(0);
  expect(await designProblems(page)).toEqual([]);

  await page.goto('/#/titel/serie/70523');
  await rest('Abgebrochen').click();
  await expect(page.getByRole('button', { name: 'Schaue ich' })).toHaveAttribute('aria-pressed', 'true');
});

test('Bei Filmen gibt es das nicht', async ({ page, request }) => {
  await request.post('/api/watchlist', { data: { kind: 'film', tmdb_id: 949 } });
  await page.goto('/#/titel/film/949');
  await expect(page.getByRole('button', { name: 'Watchlist' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Pausiert' })).toHaveCount(0);
});
