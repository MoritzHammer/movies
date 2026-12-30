import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';
import { card, clear, fakePosters, log } from './helpers.mjs';

test.beforeEach(async ({ page, request }) => { await fakePosters(page); await clear(request); });

const list = (request, tmdb_id) => request.post('/api/watchlist', { data: { kind: 'film', tmdb_id } });
const prio = (request, tmdb_id, priority) => request.put('/api/watchlist/priority', { data: { kind: 'film', tmdb_id, priority } });
const ids = (page) => page.locator('.wall > li').evaluateAll((all) => all.map((li) => li.dataset.key));
const button = (page, name) => page.getByRole('button', { name, exact: true });

test('Watchlist: Priorität wählen, höchste steht vorn und auf dem Plakat', async ({ page, request }) => {
  await page.setViewportSize({ width: 320, height: 640 });
  for (const id of [949, 603]) await list(request, id);
  // Gespeichert wird sekundengenau. In derselben Sekunde zählte, was ein früherer Test zuerst angelegt hat.
  await page.waitForTimeout(1100);
  await list(request, 78);
  await prio(request, 603, 3);
  await page.goto('/#/titel/film/949');
  const field = page.getByLabel('Priorität (1 bis 10)');
  await expect(field).toBeHidden();
  await page.getByText('Planen', { exact: true }).click();
  await expect(field).toHaveValue('');
  await field.focus();
  await field.selectOption('10 / 10 (Als Nächstes)');
  await expect(page.getByText('Priorität 10 von 10 gemerkt.')).toBeVisible();
  await expect(field).toBeFocused();
  await expect(field).toHaveValue('10');
  await expect(page.locator('.plan-fold summary')).toContainText('Priorität 10');
  await expect(field).toBeVisible();
  expect(await designProblems(page)).toEqual([]);

  await page.goto('/#/?status=watchlist');
  await expect.poll(() => ids(page)).toEqual(['film/949', 'film/603', 'film/78']);
  await expect(card(page, 'Heat')).toContainText('Prio 10/10');
  await expect(page.locator('.badge--prio')).toHaveCount(2);
  expect(await designProblems(page)).toEqual([]);

  // Eine eigene Sortierung der Watchlist bleibt und gilt nur dort.
  await page.getByRole('button', { name: /^Sortieren und filtern/ }).click();
  await expect(page.getByLabel('Sortieren', { exact: true })).toHaveValue('prio');
  await page.getByLabel('Sortieren', { exact: true }).selectOption('neu');
  await button(page, 'Anzeigen').click();
  await expect.poll(async () => (await ids(page))[0]).toBe('film/78');
  await page.reload();
  await expect.poll(async () => (await ids(page))[0]).toBe('film/78');

  // Angefangenes hat keine Priorität.
  await page.goto('/#/titel/film/949');
  await button(page, 'Schaue ich').click();
  await expect(button(page, 'Schaue ich')).toHaveAttribute('aria-pressed', 'true');
  await expect(field).toHaveCount(0);
});

test('Gesehenes: „Wieder schauen“ zeigt nur Gewähltes, bis es wieder gesehen ist', async ({ page, request }) => {
  for (const tmdb_id of [949, 603, 78]) await log(request, { tmdb_id, rating: 8 });
  await page.goto('/#/?status=gesehen');
  await expect(card(page)).toHaveCount(3);
  await expect(button(page, 'Wieder schauen')).toHaveCount(0);
  await prio(request, 603, 2);

  // Auch über das Schnellmenü.
  await card(page, 'Heat').click({ button: 'right' });
  const dialog = page.getByRole('dialog');
  await dialog.getByLabel('Wann wieder schauen?').selectOption('9');
  await expect(page.getByText('Priorität 9 von 10 gemerkt.')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.locator('.badge--prio')).toHaveCount(0);
  await button(page, 'Wieder schauen').click();
  await expect(button(page, 'Wieder schauen')).toBeFocused();
  await expect.poll(() => ids(page)).toEqual(['film/949', 'film/603']);
  await expect(card(page, 'Heat')).toContainText('Prio 9/10');
  expect(await designProblems(page)).toEqual([]);

  await card(page, 'Heat').click();
  // „Gesehen“ steht auch als Auswahl über der Sammlung, solange die Titelseite noch lädt.
  await page.locator('[data-status="gesehen"]').click();
  await button(page, 'Speichern').click();
  await expect(page.getByLabel('Wann wieder schauen?')).toHaveValue('');
  await page.goto('/#/?status=gesehen&wieder=1');
  await expect.poll(() => ids(page)).toEqual(['film/603']);
  await prio(request, 603, null);
  await page.reload();
  await expect(page.getByText('Nichts zum Wiederschauen')).toBeVisible();
  await button(page, 'Wieder schauen').click();
  await expect(card(page)).toHaveCount(3);
});
