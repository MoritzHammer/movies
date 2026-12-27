import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';
import { NO_WORKER, card, clear, fakePosters } from './helpers.mjs';

const mark = (request, kind, tmdb_id) => request.post('/api/watchlist', { data: { kind, tmdb_id } });

test.beforeEach(async ({ page, request }) => { await fakePosters(page); await clear(request); await request.delete('/api/jellyfin'); });
test.afterEach(({ request }) => request.delete('/api/jellyfin'));

test('Mit eigenem Konto verbinden, Watchlist filtern und trennen', async ({ page, request }) => {
  // Unter der Maus wechselt ein Knopf sonst gerade die Farbe, während der Kontrast gemessen wird.
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await mark(request, 'film', 949);
  await mark(request, 'film', 78);
  await page.goto('/#/?status=watchlist');
  await expect(card(page)).toHaveCount(2);
  const only = page.getByRole('button', { name: 'Auf Jellyfin' });
  await expect(only).toHaveCount(0);

  await page.goto('/#/dienste');
  await page.getByLabel('Dein Name bei Jellyfin').fill('Local');
  await page.getByLabel('Passwort').fill('falsch');
  await page.getByRole('button', { name: 'Verbinden' }).click();
  await expect(page.getByText('Name oder Passwort stimmt nicht.')).toBeVisible();
  await expect(page.getByLabel('Dein Name bei Jellyfin')).toHaveValue('Local');
  await page.getByLabel('Passwort').fill('geheim');
  await page.getByRole('button', { name: 'Verbinden' }).click();
  await expect(page.getByText('Verbunden als Local. Dort gibt es 2 Filme und 1 Serie.')).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Jellyfin' })).toBeFocused();
  expect(await designProblems(page)).toEqual([]);
  await page.getByRole('button', { name: 'Jetzt abgleichen' }).click();
  await expect(page.getByText('Abgeglichen.')).toBeVisible();

  await page.goto('/#/?status=watchlist');
  await expect(card(page, 'Heat')).toContainText('Läuft bei Jellyfin');
  await only.click();
  await expect(card(page)).toHaveCount(1);
  await expect(only).toBeFocused();
  await page.reload();
  await expect(only).toHaveAttribute('aria-pressed', 'true');
  await expect(card(page)).toHaveCount(1);
  expect(await designProblems(page)).toEqual([]);
  await page.goto('/#/titel/film/949');
  await expect(page.getByText('Auf Jellyfin vorhanden')).toBeVisible();

  await page.goto('/#/dienste');
  await page.getByRole('button', { name: 'Trennen' }).click();
  await expect(page.getByLabel('Passwort')).toBeVisible();
  // Eine alte Adresse mit Filter zeigt wieder alles.
  await page.goto('/#/?status=watchlist&jellyfin=1');
  await expect(card(page)).toHaveCount(2);
  await expect(only).toHaveCount(0);
});

test.describe(() => {
  test.use(NO_WORKER);
  test('Abgelaufene Anmeldung: Hinweis auf der Watchlist und neu anmelden', async ({ page, request }) => {
    const problem = 'Deine Anmeldung bei Jellyfin gilt nicht mehr. Bitte verbinde dich neu.';
    await mark(request, 'film', 949);
    await page.route('**/api/jellyfin/watchlist', (r) => r.fulfill({ json: { connected: true, titles: [{ kind: 'film', tmdb_id: 949 }], problem } }));
    await page.route('**/api/jellyfin', (r) => r.fulfill({ json: { name: 'Local', library_at: null, films: 0, shows: 0, expired: true, problem } }));
    await page.goto('/#/?status=watchlist');
    await expect(card(page, 'Heat')).toContainText('Läuft bei Jellyfin');
    await page.getByRole('alert').getByRole('link', { name: 'Meine Dienste' }).click();
    await expect(page.getByRole('alert')).toContainText('gilt nicht mehr');
    await expect(page.getByLabel('Passwort')).toBeVisible();
  });
});
