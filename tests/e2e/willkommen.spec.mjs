import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';
import { NO_WORKER, clear, fakePosters } from './helpers.mjs';

const progress = (request, setup) => request.put('/api/me/progress', { data: { setup } });
const question = (page) => page.getByRole('dialog', { name: 'Welche Dienste hast du?' });
const service = (page, name) => question(page).locator('.service').filter({ has: page.getByText(name, { exact: true }) });
const chosen = async (request) => (await (await request.get('/api/streaming/services')).json()).filter((s) => s.chosen).map((s) => s.name);

test.beforeEach(async ({ page, request }) => {
  await fakePosters(page);
  await clear(request);
  await progress(request, 'offen');
});
test.afterEach(async ({ request }) => { await clear(request); await progress(request, 'fertig'); });

test('Beim ersten Öffnen wird nach den Diensten gefragt, auch nach IPTV', async ({ page, request }) => {
  await request.post('/api/watchlist', { data: { kind: 'film', tmdb_id: 949 } });
  await page.goto('/#/titel/film/949');
  await expect(question(page)).toBeVisible();
  await expect(page.getByText('Bei deinem IPTV')).toHaveCount(0);

  // Ohne Antwort geht es nicht weiter, auch nicht nach dem Neuladen.
  await expect(question(page).getByRole('button', { name: /schließen|Später/ })).toHaveCount(0);
  await page.keyboard.press('Escape');
  await page.mouse.click(3, 3);
  await expect(question(page)).toBeVisible();
  await page.reload();
  await expect(question(page)).toBeVisible();

  for (const colorScheme of ['light', 'dark']) {
    await page.emulateMedia({ colorScheme });
    await page.reload(); // sonst misst der Test mitten im Farbwechsel der Knöpfe
    await expect(question(page)).toBeVisible();
    for (const [width, height] of [[320, 640], [390, 844], [1440, 900]]) {
      await page.setViewportSize({ width, height });
      expect(await designProblems(page)).toEqual([]);
      if (process.env.SHOTS && width > 320) await page.screenshot({ path: `${process.env.SHOTS}/${colorScheme}-${width}.png` });
    }
  }

  await expect(question(page).getByRole('button', { name: 'Ich habe keinen davon' })).toBeVisible();
  await service(page, 'IPTV').click();
  await question(page).getByLabel('Nicht dabei?').fill('magenta');
  await service(page, 'MagentaTV').click();
  await question(page).getByRole('button', { name: 'Fertig' }).click();
  await expect(question(page)).toHaveCount(0);
  // Die Seite darunter kennt die Auswahl sofort.
  await expect(page.getByText('Bei deinem IPTV')).toBeVisible();
  expect((await chosen(request)).sort()).toEqual(['IPTV', 'MagentaTV']);
  await page.reload();
  await expect(page.getByText('Bei deinem IPTV')).toBeVisible();
  await expect(question(page)).toHaveCount(0);
});

test('„Keinen davon“ ist eine Antwort, danach kommt die Frage nicht wieder', async ({ page, request }) => {
  await page.goto('/');
  await question(page).getByRole('button', { name: 'Ich habe keinen davon' }).click();
  await expect(question(page)).toHaveCount(0);
  const me = page.waitForResponse('**/api/me');
  await page.reload();
  expect((await (await me).json()).setup).toBe('fertig');
  await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
  await expect(question(page)).toHaveCount(0);
  expect(await chosen(request)).toEqual([]);
});

test('Wer schon Dienste gewählt hat, wird nicht gefragt', async ({ page, request }) => {
  await request.put('/api/streaming/services', { data: { ids: [8] } });
  const saved = page.waitForResponse('**/api/me/progress');
  await page.goto('/');
  await saved;
  await expect(question(page)).toHaveCount(0);
  expect(await chosen(request)).toEqual(['Netflix']);
});

test.describe('bei Störungen', () => {
  test.use(NO_WORKER);

  test('Lässt sich die Antwort nicht speichern, sperrt die Frage niemanden aus', async ({ page }) => {
    await page.route('**/api/streaming/services', (r) => (r.request().method() === 'PUT' ? r.abort() : r.fallback()));
    await page.goto('/');
    await service(page, 'Netflix').click();
    await question(page).getByRole('button', { name: 'Fertig' }).click();
    await expect(page.getByText('Der Server ist gerade nicht erreichbar.')).toBeVisible();
    await expect(service(page, 'Netflix')).toHaveAttribute('aria-pressed', 'true');
    await question(page).getByRole('button', { name: 'Später' }).click();
    await expect(question(page)).toHaveCount(0);
    await page.unroute('**/api/streaming/services');
    await page.reload();
    await expect(question(page)).toBeVisible();
  });

  test('Ohne TMDB kommt die Frage erst beim nächsten Öffnen', async ({ page }) => {
    await page.route('**/api/streaming/services', (r) => r.fulfill({ status: 502, json: { message: 'TMDB ist nicht erreichbar.' } }));
    const failed = page.waitForResponse('**/api/streaming/services');
    await page.goto('/');
    await failed;
    await expect(question(page)).toHaveCount(0);
    await page.unroute('**/api/streaming/services');
    await page.reload();
    await expect(question(page)).toBeVisible();
  });
});
