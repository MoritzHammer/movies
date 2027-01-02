import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';
import { NO_WORKER, clear, fakePosters, log } from './helpers.mjs';

test.beforeEach(async ({ page, request }) => { await fakePosters(page); await clear(request); });

const panel = (page, name) => page.getByRole('region', { name, exact: true });
const later = (request, tmdb_id) => request.post('/api/watchlist', { data: { kind: 'film', tmdb_id } });

test('Unten fünf Ziele wie in der Bibliothek, die Statistik am Handy unter Mehr', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/#/entdecken');
  const nav = page.locator('.bottom-nav a');
  await expect(nav).toHaveText(['Sammlung', 'Tagebuch', 'Suche', 'Entdecken', 'Mehr']);
  await expect(nav.nth(3)).toHaveAttribute('aria-current', 'page');
  // Auch auf dem schmalsten Handy ragt kein Ziel aus der Leiste.
  await page.setViewportSize({ width: 320, height: 640 });
  expect(await page.locator('.bottom-nav').evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0);
  await nav.nth(4).click();
  await page.getByRole('link', { name: 'Statistik' }).click();
  await expect(page.getByRole('heading', { name: 'Statistik', level: 1 })).toBeVisible();
  await expect(page.locator('#back a')).toHaveText('← Mehr');
  await page.goto('/#/rueckblick');
  await expect(page.locator('#back a')).toHaveText('← Statistik');
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.locator('.nav-tabs').getByRole('link', { name: 'Statistik' }).click();
  await expect(page.locator('#back')).toBeHidden();
});

test('Film nach Genre ziehen und vormerken, er bleibt beim Zurückgehen stehen', async ({ page }) => {
  await page.goto('/#/entdecken');
  const genre = panel(page, 'Überraschungsfilm');
  await genre.getByLabel('Woher').selectOption('Krimi');
  await genre.getByRole('button', { name: 'Film ziehen' }).click();
  await expect(genre).toContainText('Blade Runner 2049');
  await expect(genre).toContainText('Hoch bewertet bei TMDB');
  await genre.getByRole('link', { name: 'Ansehen' }).click();
  await expect(page.getByRole('heading', { name: 'Blade Runner 2049', level: 1 })).toBeVisible();
  await page.goBack();
  await expect(genre.getByLabel('Woher')).toHaveValue('genre:80');
  await genre.getByRole('button', { name: '+ Watchlist' }).click();
  await expect(genre.getByRole('button', { name: 'Auf der Watchlist' })).toBeDisabled();
  // Mehr kennt das nachgebaute TMDB in dem Genre nicht, und Vorgemerktes kommt nicht wieder.
  await genre.getByRole('button', { name: 'Noch einen ziehen' }).click();
  await expect(genre.getByRole('alert')).toContainText('nichts Neues');
});

test('Überraschungsfilm aus der gewählten Quelle', async ({ page }) => {
  await page.goto('/#/entdecken');
  const surprise = panel(page, 'Überraschungsfilm');
  await surprise.getByLabel('Woher').selectOption('TMDB');
  const request = page.waitForRequest('**/api/discover/surprise?quelle=tmdb');
  await surprise.getByRole('button', { name: 'Film ziehen' }).click();
  await request;
  await expect(surprise.locator('.discover-film')).toContainText('Hoch bewertet bei TMDB');
  await expect(surprise.getByRole('button', { name: 'Noch einen ziehen' })).toBeFocused();
});

test('Aus deinem Regal zeigt nur Verfügbares von der Watchlist', async ({ page, request }) => {
  await page.goto('/#/entdecken');
  const shelf = panel(page, 'Aus deinem Regal');
  await expect(shelf.getByRole('link', { name: 'Meine Dienste wählen' })).toBeVisible();
  await later(request, 949);
  await later(request, 603);
  await request.put('/api/streaming/services', { data: { ids: [8] } });
  await page.reload();
  await expect(shelf.locator('.wall a')).toHaveCount(1);
  await expect(shelf.locator('.wall a')).toContainText('Läuft bei Netflix');
});

test('Bestenlisten mit Platz, Gesehenem und allen Titeln', async ({ page, request }) => {
  await log(request, { tmdb_id: 949, rating: 9 });
  await later(request, 603);
  await page.goto('/#/entdecken');
  const lists = panel(page, 'Bestenlisten');
  await expect(lists.locator('.wall a')).toHaveCount(12);
  await expect(lists.locator('.wall a').first()).toContainText('Platz 1: Heat, 1995');
  await expect(lists.locator('.wall a').first()).toContainText('4,5 ★');
  await expect(lists.locator('.wall a').nth(1)).toContainText('Watchlist');
  await expect(lists).toContainText('1 von 37 gesehen');
  await lists.getByRole('button', { name: 'Alle 37 anzeigen' }).click();
  await expect(lists.locator('.wall a')).toHaveCount(37);
  await expect(lists.locator('.wall a').nth(12)).toBeFocused();

  // Eine feste Liste. Filme, die TMDB nicht kennt, stehen mit dem Namen aus der Liste da.
  await lists.getByRole('button', { name: 'Regie', exact: true }).click();
  await expect(lists.getByRole('heading', { level: 3 })).toHaveText('Beste Filme aller Zeiten, gewählt von Regieleuten');
  await expect(lists.locator('.wall a').first()).toContainText('Platz 1: 2001: Odyssee im Weltraum, 1968');
  await expect(lists.getByRole('link', { name: 'Sight and Sound, 2022' })).toHaveAttribute('href', /^https:\/\/www\.bfi\.org\.uk\//);
  await page.locator('summary', { hasText: 'Bestenlisten' }).click();
  await page.reload();
  await expect(panel(page, 'Überraschungsfilm').getByRole('button')).toBeVisible();
  await expect(lists.locator('.wall')).toBeHidden();
});

test('Bestenlisten nach Jahren filtern, mit der Leiste und getippt', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/#/entdecken');
  const lists = panel(page, 'Bestenlisten');
  const [from, to] = [lists.getByRole('spinbutton', { name: 'Von' }), lists.getByRole('spinbutton', { name: 'Bis' })];
  await lists.locator('summary', { hasText: 'Jahre' }).click();
  const thisYear = String(new Date().getFullYear());
  await expect(from).toHaveValue('1916');
  await expect(to).toHaveValue(thisYear);
  await expect(lists.getByRole('button', { name: 'Alle Jahre' })).toBeHidden();

  await from.fill('2015');
  await from.press('Enter');
  await expect(lists).toContainText('gesehen, ab 2015');
  await expect(lists.locator('.wall a').first()).toContainText('Blade Runner 2049, 2017');
  // Nach dem Zurückgehen stehen die Jahre noch da, und man sieht sie.
  await page.goto('/#/tagebuch');
  await expect(page.getByRole('heading', { name: 'Tagebuch', level: 1 })).toBeVisible();
  await page.goBack();
  await expect(from).toHaveValue('2015');
  await expect(lists).toContainText('gesehen, ab 2015');

  // Die Jahre gelten auch für die nächste Liste. Der Platz ist der aus der ganzen Liste.
  await lists.getByRole('button', { name: 'Seit 2000' }).click();
  await expect(lists).toContainText('ab 2015');
  await expect(lists.locator('.wall a').first()).not.toContainText('Platz 1:');
  await lists.getByRole('button', { name: 'Oscar' }).click();
  await expect(lists).toContainText('ab 2015 (Jahr der Verleihung)');

  // Den linken Griff bis über den rechten ziehen: nur noch dieses Jahr.
  await lists.getByRole('button', { name: 'Regie', exact: true }).click();
  // In die Mitte, sonst kann die untere Leiste darüberliegen.
  await lists.locator('.years-track').evaluate((el) => el.scrollIntoView({ block: 'center' }));
  const box = await lists.locator('.years-track').boundingBox();
  const inner = box.width - 44;
  const at = (year) => box.x + 22 + (inner * (year - 1916)) / (thisYear - 1916);
  await page.mouse.move(at(2015), box.y + 22);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width + 20, box.y + 22, { steps: 4 });
  await expect(from).toHaveValue(thisYear);
  await page.mouse.up();
  await expect(lists).toContainText(`Kein Film, aus ${thisYear}`);
  await expect(lists).toContainText('Unter „TMDB“ stehen auch neue Filme');

  // Liegen beide Griffe aufeinander, geht es auch wieder zurück.
  await page.mouse.move(at(thisYear), box.y + 22);
  await page.mouse.down();
  await page.mouse.move(at(1990), box.y + 22, { steps: 4 });
  await page.mouse.up();
  await expect(lists).toContainText('gesehen, ab 19');
  await expect(to).toHaveValue(thisYear);

  await lists.getByRole('button', { name: 'Alle Jahre' }).click();
  await expect(from).toHaveValue('1916');
  await expect(lists).toContainText('0 von 104 gesehen');
  // Auch mit den Pfeiltasten.
  await lists.getByRole('slider', { name: 'Bis Jahr' }).press('ArrowLeft');
  await expect(lists).toContainText(`gesehen, bis ${thisYear - 1}`);
});

test('Mit gezogenem Film und ganzer Liste gelten die Designregeln', async ({ page }) => {
  // Knöpfe blenden um, erst danach stimmt ihr Kontrast.
  const settled = () => expect.poll(() => page.evaluate(() => !document.querySelector('button[data-draw]:disabled') && document.getAnimations().length === 0)).toBe(true);
  for (const width of [320, 1280]) {
    await page.setViewportSize({ width, height: 800 });
    await page.goto('/#/entdecken');
    const genre = panel(page, 'Überraschungsfilm');
    await genre.getByLabel('Woher').selectOption('Krimi');
    await genre.locator('[data-draw]').click();
    await expect(genre).toContainText('Blade Runner 2049');
    await settled();
    expect(await designProblems(page)).toEqual([]);
    await page.locator('[data-list="palme"]').click();
    await page.locator('summary', { hasText: 'Jahre' }).click();
    await expect(panel(page, 'Bestenlisten').getByRole('heading', { level: 3 })).toHaveText('Goldene Palme von Cannes');
    await page.evaluate(() => scrollTo(0, 0));
    await settled();
    expect(await designProblems(page)).toEqual([]);
    await page.reload();
  }
});

test.describe(() => {
  test.use(NO_WORKER);
  test('Eine Liste, die nicht lädt, lässt sich noch einmal holen', async ({ page }) => {
    await page.route('**/api/discover/lists/tmdb', (r) => r.fulfill({ status: 502, contentType: 'application/json', body: '{"message":"TMDB ist gerade nicht erreichbar."}' }));
    await page.goto('/#/entdecken');
    const lists = panel(page, 'Bestenlisten');
    await expect(lists.getByRole('alert')).toContainText('nicht erreichbar');
    await page.unroute('**/api/discover/lists/tmdb');
    await lists.getByRole('button', { name: 'Erneut versuchen' }).click();
    await expect(lists.locator('.wall a')).toHaveCount(12);
  });
});

test('Drei Tipps nach Zeit und die Suche mit anderen stehen neben „Finde Film“', async ({ page, request }) => {
  await later(request, 603);
  await page.goto('/#/entdecken');
  const stage = page.getByRole('region', { name: 'Was schauen wir heute?' });
  await expect(stage.getByRole('button')).toHaveText(['Finde Film', 'Finde Serie']);
  await expect(stage.getByRole('link', { name: 'Mit anderen suchen' })).toHaveAttribute('href', '#/gruppen');
  await stage.getByRole('link', { name: 'Drei Tipps nach Zeit' }).click();
  await page.getByRole('button', { name: '90 Min.' }).click();
  await expect(page.getByRole('button', { name: '90 Min.' })).toHaveAttribute('aria-pressed', 'true');
});

test('Bestenlisten rutschen nicht weg, wenn die Kacheln darüber fertig laden', async ({ browser, baseURL }) => {
  const page = await browser.newPage({ viewport: { width: 820, height: 1180 }, baseURL, ...NO_WORKER });
  await fakePosters(page);
  let go;
  const held = new Promise((resolve) => { go = resolve; });
  for (const path of ['streaming', 'discover/new', 'discover/people']) await page.route(`**/api/${path}`, async (r) => { await held; await r.continue(); });
  await page.goto('/#/entdecken');
  await expect(page.getByText(/^Ich sehe nach/)).toHaveCount(3);
  await expect(page.getByRole('link', { name: /^Platz 1:/ })).toBeVisible();
  const top = async () => (await page.getByRole('button', { name: 'TMDB' }).boundingBox()).y;
  const before = await top();
  expect(await designProblems(page)).toEqual([]);
  go();
  await expect(page.getByRole('link', { name: 'Meine Dienste wählen' })).toBeVisible();
  await expect(page.getByText('Gerade nichts Neues')).toBeVisible();
  expect(Math.abs(await top() - before)).toBeLessThan(2);
  await page.close();
});

test('„Neu für dich“ zeigt neue Staffeln und neue Teile von Filmreihen', async ({ page, request }) => {
  await page.goto('/#/entdecken');
  const fresh = panel(page, 'Neu für dich');
  await expect(fresh).toContainText('Gerade nichts Neues');
  await expect(fresh.getByRole('link', { name: 'Kommende Starts' })).toBeVisible();
  await log(request, { tmdb_id: 78, watched_on: '2000-01-01' });
  await log(request, { kind: 'serie', tmdb_id: 70523, season: 2, watched_on: '2020-01-01' });
  await page.reload();
  // Das Neueste zuerst.
  await expect(fresh.locator('.wall a')).toHaveCount(2);
  await expect(fresh.locator('.wall a').first()).toContainText('Dark');
  await expect(fresh.locator('.wall a').first()).toContainText('Staffel 3');
  await expect(fresh.locator('.wall a').nth(1)).toContainText('Teil 2 von Blade Runner');
  for (const width of [320, 1280]) {
    await page.setViewportSize({ width, height: 800 });
    expect(await designProblems(page)).toEqual([]);
  }
  await fresh.getByRole('link', { name: 'Als Liste' }).click();
  await page.getByRole('button', { name: '„Blade Runner 2049“ ausblenden' }).click();
  await expect(page.locator('#main .list-row')).toHaveCount(1);
  await page.evaluate(() => { location.hash = '#/entdecken'; });
  await expect(fresh.locator('.wall a')).toHaveCount(1);
  // Zurücknehmen, damit Ausgeblendetes andere Tests nicht stört.
  await page.getByRole('button', { name: 'Rückgängig' }).click();
  await expect.poll(async () => (await (await request.get('/api/discover/new')).json()).films.length).toBe(1);
});
