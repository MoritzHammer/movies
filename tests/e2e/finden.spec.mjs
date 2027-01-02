import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';
import { fakePosters, NO_WORKER } from './helpers.mjs';

// Mehrere Nutzer, deshalb der Server mit Anmeldung wie in gruppen.spec.mjs.
const baseURL = `http://127.0.0.1:${process.env.TEST_GROUPS_PORT || '4197'}`;
const as = (name) => ({ 'remote-user': name.toLowerCase(), 'remote-name': name });
test.use({ ...NO_WORKER, baseURL, extraHTTPHeaders: as('Moritz'), viewport: { width: 390, height: 844 } });

let users;
let group;
test.beforeEach(async ({ page, playwright }) => {
  await fakePosters(page);
  users = {};
  for (const name of ['Moritz', 'Anna']) {
    const user = users[name] = await playwright.request.newContext({ baseURL, extraHTTPHeaders: as(name) });
    for (const g of (await (await user.get('/api/groups')).json()).groups) await (g.is_owner ? user.delete(`/api/groups/${g.id}`) : user.post(`/api/groups/${g.id}/leave`));
    for (const { id } of await (await user.get('/api/watchlist')).json()) await user.delete(`/api/watchlist/${id}`);
    for (const d of await (await user.get('/api/decisions')).json()) await user.delete(`/api/decisions/${d.kind}/${d.tmdb_id}`);
    const open = await (await user.get('/api/rounds/guest')).json();
    if (open) await user.delete(`/api/rounds/${open}`);
    await user.put('/api/streaming/services', { data: { ids: name === 'Anna' ? [8] : [] } });
  }
  const { people } = await (await users.Moritz.get('/api/groups')).json();
  group = (await (await users.Moritz.post('/api/groups', { data: { name: 'Filmabend', invite: [people.find((p) => p.name === 'Anna').id] } })).json()).id;
  await users.Anna.post(`/api/groups/${group}/join`);
});
test.afterEach(async () => {
  await users.Anna.put('/api/streaming/services', { data: { ids: [] } });
  await Promise.all(Object.values(users).map((u) => u.dispose()));
});

const card = (page) => page.locator('.swipe-card');
const button = (page, name) => page.getByRole('button', { name, exact: true });
const position = (page) => page.locator('.page-head [role=status]');
/** Tippt n-mal und wartet jedes Mal auf die nächste Karte. */
async function tap(page, name, times, total = 10) {
  const start = Number((await position(page).textContent()).split(' ')[0]);
  for (let i = 1; i <= times; i++) {
    await button(page, name).click();
    if (start + i <= total) await expect(position(page)).toContainText(`${start + i} von`);
  }
}
/** Wischt die Karte mit der Maus, am Handy tut der Finger dasselbe. */
async function swipe(page, by) {
  const box = await card(page).boundingBox();
  const [x, y] = [box.x + box.width / 2, box.y + 60];
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + by / 2, y, { steps: 3 });
  await page.mouse.move(x + by, y, { steps: 3 });
  await page.mouse.up();
}
const section = (page, name) => page.locator('section', { has: page.getByRole('heading', { name, exact: true }) });

test('Gruppe: Genres wählen, wischen, aufhören, Überschneidung sehen', async ({ page }) => {
  await users.Moritz.post('/api/watchlist', { data: { kind: 'film', tmdb_id: 949 } });
  await page.goto(`/#/gruppe/${group}`);
  await button(page, 'Finde Film').click();
  await expect(page.locator('h1')).toHaveText('Finde Film');
  await button(page, 'Krimi').click();
  await page.getByLabel('Weiteres Genre').selectOption({ label: 'Mystery' });
  await expect(button(page, 'Mystery')).toHaveAttribute('aria-pressed', 'true');
  await button(page, 'Mystery').click();
  await button(page, 'Vorschläge holen').click();
  await expect(page.locator('#main')).toContainText('Es fehlt noch: Anna.');

  // Anna sieht den Hinweis. Sobald sie gewählt hat, geht es bei Moritz von selbst weiter.
  const news = await (await users.Anna.get('/api/news')).json();
  expect(news.rounds).toHaveLength(1);
  const url = `/api/rounds/${news.rounds[0].id}`;
  expect((await users.Anna.put(`${url}/genres`, { data: { genres: [35] } })).status()).toBe(204);
  await expect(position(page)).toHaveText('1 von 10', { timeout: 10_000 });
  await expect(card(page)).toContainText('Heat');
  await expect(card(page)).toContainText('Läuft bei Netflix (Anna)');
  await expect(card(page)).toContainText('Auf deiner Watchlist');

  await swipe(page, 40); // Zu kurz zählt nicht.
  await expect(position(page)).toHaveText('1 von 10');
  await swipe(page, 160);
  await expect(position(page)).toHaveText('2 von 10 · 1 Ja');
  await swipe(page, -160);
  await expect(position(page)).toHaveText('3 von 10 · 1 Ja');
  await button(page, 'Einen zurück').click();
  await expect(position(page)).toHaveText('2 von 10 · 1 Ja');
  await button(page, 'Ja').click();
  await expect(position(page)).toHaveText('3 von 10 · 2 Ja');

  // Ein Blick auf die Seite des Films verliert den Platz nicht.
  await card(page).getByRole('link').click();
  await page.locator('#back a').click();
  await expect(position(page)).toHaveText('3 von 10 · 2 Ja');
  await button(page, 'Aufhören').click();
  await expect(page.locator('#main')).toContainText('Du bist fertig. Anna wischt noch.');

  for (const film of (await (await users.Anna.get(url)).json()).films) await users.Anna.put(`${url}/vote`, { data: { tmdb_id: film.tmdb_id, yes: film.tmdb_id === 949 } });
  await expect(section(page, 'Wollt ihr beide').locator('.list-row')).toHaveText(/Heat/, { timeout: 10_000 });
  await button(page, 'Weiter wischen').click();
  await expect(position(page)).toHaveText('3 von 10 · 2 Ja');
  await button(page, 'Aufhören').click();

  // Gemerkt und wieder vergessen.
  await page.goto('/#/entscheidungen');
  await expect(page.locator('.list-row')).toHaveCount(2);
  await page.getByRole('button', { name: '„Heat“ vergessen' }).click();
  await expect(page.locator('.list-row')).toHaveCount(1);
  await page.getByRole('button', { name: 'Rückgängig' }).click();
  await expect(page.locator('.list-row')).toHaveCount(2);
});

test('Gast: kommt ohne Anmeldung über den Link, und nach dem Ende nicht mehr', async ({ page, browser }) => {
  await users.Moritz.put('/api/streaming/services', { data: { ids: [8] } });
  await page.goto('/#/gruppen');
  await section(page, 'Mit einem Gast').getByRole('button', { name: 'Finde Film' }).click();
  await expect(button(page, 'Link senden')).toBeVisible();
  const { link } = await (await users.Moritz.get(`/api/rounds/${page.url().split('/').at(-1)}`)).json();

  const context = await browser.newContext({ ...NO_WORKER, baseURL, extraHTTPHeaders: {}, viewport: { width: 390, height: 844 } });
  const guest = await context.newPage();
  await fakePosters(guest);
  // Der Proxy lässt ohne Anmeldung nur /ext und /kit durch.
  const closed = [];
  guest.on('request', (r) => { if (r.url().startsWith(baseURL) && !/^\/(ext|kit)\//.test(new URL(r.url()).pathname)) closed.push(r.url()); });
  const errors = [];
  guest.on('pageerror', (e) => errors.push(e.message));
  expect((await context.request.get('/api/rounds/guest')).status()).toBe(401);
  await guest.goto(link);
  await expect(guest.locator('#main')).toContainText('Mit Moritz');
  await expect(guest.getByLabel('Wie viele Filme?')).toHaveCount(0);
  expect(await designProblems(guest)).toEqual([]);
  await button(guest, 'Komödie').click();
  await button(guest, 'Vorschläge holen').click();
  await expect(guest.locator('#main')).toContainText('Es fehlt noch: Moritz.');
  await button(page, 'Vorschläge holen').click();
  await expect(position(page)).toHaveText('1 von 10');
  await expect(position(guest)).toHaveText('1 von 10', { timeout: 10_000 });
  await expect(card(guest).getByRole('link')).toHaveCount(0);
  expect(await designProblems(guest)).toEqual([]);

  await tap(guest, 'Ja', 10);
  await expect(guest.locator('#main')).toContainText('Moritz wischt noch.');
  await tap(page, 'Ja', 3);
  await button(page, 'Aufhören').click();
  await expect(section(page, 'Wollt ihr beide').locator('.list-row')).toHaveCount(3);
  await expect(section(guest, 'Wollt ihr beide').locator('.list-row')).toHaveCount(3, { timeout: 10_000 });
  await expect(button(guest, 'Neue Suche')).toHaveCount(0);
  expect(await designProblems(guest)).toEqual([]);

  // Die nächste Suche geht mit demselben Link weiter.
  await button(page, 'Neue Suche').click();
  await expect(button(page, 'Vorschläge holen')).toBeVisible();
  await expect(button(guest, 'Vorschläge holen')).toBeVisible({ timeout: 10_000 });
  await button(page, 'Vorschläge holen').click();
  await button(page, 'Suche beenden').click();
  await page.getByRole('alertdialog').getByRole('button', { name: 'Beenden' }).click();
  await expect(section(page, 'Mit einem Gast').getByRole('button', { name: 'Finde Film' })).toBeVisible();
  await guest.reload();
  await expect(guest.locator('#main')).toContainText('Diese Suche ist vorbei');
  expect([closed, errors]).toEqual([[], []]);
  await context.close();
});

test('Bis zum Match: Es kommen Filme nach, ein gemeinsames Ja beendet die Suche für beide, weitersuchen geht', async ({ page }) => {
  await page.goto(`/#/gruppe/${group}`);
  await button(page, 'Finde Film').click();
  await page.getByLabel('Wie viele Filme?').selectOption('Bis zum Match');
  await expect(page.locator('#main')).toContainText('bis ihr alle zu demselben Ja sagt');
  await button(page, 'Vorschläge holen').click();
  await expect(page.locator('#main')).toContainText('Es fehlt noch: Anna.');
  const url = `/api/rounds/${page.url().split('/').at(-1)}`;
  await users.Anna.put(`${url}/genres`, { data: { genres: [] } });
  await expect(position(page)).toHaveText('Film 1', { timeout: 10_000 });
  const films = async () => (await (await users.Anna.get(url)).json()).films;
  const first = await films();
  expect(first).toHaveLength(20);

  // Kurz vor dem Ende kommen weitere dazu, ohne dass jemand etwas tut.
  for (let i = 1; i <= 20; i++) {
    await button(page, 'Nein').click();
    await expect(position(page)).toHaveText(`Film ${i + 1}`);
  }
  const all = await films();
  expect(all.length).toBeGreaterThan(20);
  expect(new Set(all.map((f) => f.tmdb_id)).size).toBe(all.length);

  // Anna sagt Ja, während Moritz vor dem Film sitzt: Sein Ja ist das Match.
  const yes = (tmdb_id) => users.Anna.put(`${url}/vote`, { data: { tmdb_id, yes: true } });
  await yes(all[20].tmdb_id);
  await button(page, 'Ja').click();
  await expect(page.getByRole('heading', { name: 'Ihr habt ein Match' })).toBeVisible();
  await expect(page.locator('.match')).toContainText(all[20].title);
  expect(await designProblems(page)).toEqual([]);
  if (process.env.BILDER) await page.screenshot({ path: `${process.env.BILDER}/match.png` });

  // Anna sucht weiter, das holt auch Moritz zurück. Danach kommt das Match von ihr, und Moritz sieht es beim Wischen.
  await users.Anna.put(`${url}/stop`, { data: { stopped: false } });
  await expect(position(page)).toContainText('Film 22', { timeout: 10_000 });
  await button(page, 'Einen zurück').click();
  await button(page, 'Einen zurück').click();
  await button(page, 'Ja').click();
  await yes(all[19].tmdb_id);
  await expect(page.locator('.match')).toContainText(all[19].title, { timeout: 10_000 });
  await expect(section(page, 'Davor gefunden').locator('.list-row')).toHaveCount(1);
});

test('Allein: von Entdecken aus, mit Anzahl, ohne Treffer bleibt die Auswahl, nichts wird gemerkt', async ({ page }) => {
  await page.goto('/#/entdecken');
  await button(page, 'Finde Film').click();
  await button(page, 'Horror').click();
  await button(page, 'Vorschläge holen').click();
  await expect(page.getByRole('alert')).toContainText('gerade nichts');
  await expect(button(page, 'Horror')).toHaveAttribute('aria-pressed', 'true');
  await button(page, 'Horror').click();
  await page.getByLabel('Wie viele Filme?').selectOption('20');
  await expect(page.locator('#main')).toContainText('Was du schon kennst, fehlt.');
  await page.getByLabel('Nur Ungesehenes').uncheck();
  await expect(page.locator('#main')).not.toContainText('Was du schon kennst');
  await button(page, 'Vorschläge holen').click();
  await expect(position(page)).toHaveText('1 von 20');
  expect((await (await users.Moritz.get(`/api/rounds/${page.url().split('/').at(-1)}`)).json()).unseen).toBe(false);
  // Mit der Tastatur geht es auch.
  await button(page, 'Ja').focus();
  await page.keyboard.press('ArrowRight');
  await expect(position(page)).toHaveText('2 von 20 · 1 Ja');
  await page.keyboard.press('ArrowLeft');
  await expect(position(page)).toHaveText('3 von 20 · 1 Ja');
  await button(page, 'Aufhören').click();
  await expect(section(page, 'Deine Auswahl').locator('.list-row')).toHaveCount(1);
  expect(await (await users.Moritz.get('/api/decisions')).json()).toEqual([]);

  await page.goto('/#/entdecken');
  await button(page, 'Finde Serie').click();
  await expect(page.locator('h1')).toHaveText('Finde Serie');
  await button(page, 'Vorschläge holen').click();
  await expect(position(page)).toContainText('1 von');
  await expect(card(page)).toContainText(/Breaking Bad|Dark|Zwilling|Übermorgen/);
});

test('Gesehen: trägt ohne Datum ins eigene Tagebuch ein, „Einen zurück“ nimmt es zurück', async ({ page }) => {
  const diary = async () => (await (await users.Moritz.get('/api/diary')).json()).map((e) => e.watched_on);
  for (const { id } of await (await users.Moritz.get('/api/diary')).json()) await users.Moritz.delete(`/api/diary/${id}`);
  const { id } = await (await users.Moritz.post('/api/rounds', { data: { kind: 'film' } })).json();
  await users.Moritz.put(`/api/rounds/${id}/genres`, { data: { genres: [] } });
  await page.goto(`/#/finden/${id}`);
  const title = await card(page).getAttribute('aria-label');
  await page.setViewportSize({ width: 320, height: 640 });
  expect(await designProblems(page)).toEqual([]);
  await button(page, 'Gesehen').click();
  await expect(position(page)).toContainText('2 von');
  await expect(button(page, 'Gesehen')).toBeFocused();
  await expect.poll(diary).toEqual(['']);
  await button(page, 'Einen zurück').click();
  await expect(card(page)).toHaveAttribute('aria-label', title);
  await expect.poll(diary).toEqual([]);
});

test('Ja und Nein bleiben beim Wischen und unter der Maus lesbar', async ({ page }) => {
  const { id } = await (await users.Moritz.post('/api/rounds', { data: { kind: 'film', group_id: group } })).json();
  for (const name of ['Moritz', 'Anna']) await users[name].put(`/api/rounds/${id}/genres`, { data: { genres: [] } });
  const look = (name) => button(page, name).evaluate(async (btn) => {
    await Promise.allSettled(btn.getAnimations().map((a) => a.finished)); // Erst nach dem Farbwechsel messen.
    const { color, backgroundColor } = getComputedStyle(btn);
    return { color, background: backgroundColor };
  });
  /** Helligkeitsunterschied nach WCAG, 1 heißt unsichtbar. */
  const contrast = ({ color, background }) => {
    const light = (c) => c.match(/[\d.]+/g).slice(0, 3).map((v) => v / 255).map((v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)).reduce((sum, v, i) => sum + v * [0.2126, 0.7152, 0.0722][i], 0);
    const [a, b] = [light(color), light(background)].sort((x, y) => y - x);
    return (a + 0.05) / (b + 0.05);
  };
  for (const mode of ['Tag', 'Nacht', 'Bunt']) {
    await page.goto('/#/settings/darstellung');
    await button(page, mode).click();
    await page.goto(`/#/finden/${id}`);
    await expect(position(page)).toHaveText('1 von 10');
    for (const [name, by] of [['Nein', -120], ['Ja', 120]]) {
      const calm = (await look(name)).background;
      const box = await card(page).boundingBox();
      const [x, y] = [box.x + box.width / 2, box.y + 60];
      await page.mouse.move(x, y);
      await page.mouse.down();
      await page.mouse.move(x + by, y, { steps: 4 });
      await expect(button(page, name)).toHaveClass(/is-near/);
      expect(contrast(await look(name)), `${mode}: ${name} beim Wischen`).toBeGreaterThan(4.5);
      expect((await look(name)).background, `${mode}: ${name} färbt sich`).not.toBe(calm);
      if (process.env.BILDER) await page.screenshot({ path: `${process.env.BILDER}/${mode}-zieht-${name}.png` });
      await page.mouse.move(x, y, { steps: 2 });
      await page.mouse.up();
      await button(page, name).hover();
      expect(contrast(await look(name)), `${mode}: ${name} unter der Maus`).toBeGreaterThan(4.5);
    }
    await button(page, 'Gesehen').hover();
    expect(contrast(await look('Gesehen')), `${mode}: Gesehen unter der Maus`).toBeGreaterThan(4.5);
  }
});

test('Alle Schritte halten die Designregeln ein, Tag, Nacht und Bunt', async ({ page }) => {
  test.setTimeout(120_000);
  const settled = () => expect.poll(() => page.evaluate(() => document.getAnimations().length)).toBe(0);
  for (const mode of ['Tag', 'Nacht', 'Bunt']) {
    const { id } = await (await users.Moritz.post('/api/rounds', { data: { kind: 'film', group_id: group, replaces: (await (await users.Moritz.get(`/api/groups/${group}`)).json()).round } })).json();
    const url = `/api/rounds/${id}`;
    await page.goto('/#/settings/darstellung');
    await button(page, mode).click();
    const look = async (step, at = id) => {
      for (const [width, height] of [[320, 640], [390, 844], [820, 1180], [1280, 800]]) {
        await page.setViewportSize({ width, height });
        await page.goto('/#/gruppen');
        await expect(page.locator('h1')).toHaveText('Gruppen');
        await page.goto(`/#/finden/${at}`);
        await expect(page.locator('h1')).toHaveText('Finde Film');
        await settled();
        expect(await designProblems(page), `${mode} ${width} ${step}`).toEqual([]);
        if (process.env.BILDER) await page.screenshot({ path: `${process.env.BILDER}/${mode}-${width}-${step}.png` });
        // Ja und Nein sind immer ohne Scrollen erreichbar.
        if (step === 'wischen') await expect(button(page, 'Ja')).toBeInViewport({ ratio: 1 });
      }
    };
    await look('genres');
    await users.Moritz.put(`${url}/genres`, { data: { genres: [] } });
    await look('warten');
    await users.Anna.put(`${url}/genres`, { data: { genres: [] } });
    await look('wischen');
    for (const name of ['Moritz', 'Anna']) for (const { tmdb_id } of (await (await users[name].get(url)).json()).films.slice(0, 4)) await users[name].put(`${url}/vote`, { data: { tmdb_id, yes: true } });
    for (const name of ['Moritz', 'Anna']) await users[name].put(`${url}/stop`, { data: { stopped: true } });
    await look('treffer');
    const match = (await (await users.Moritz.post('/api/rounds', { data: { kind: 'film', group_id: group, replaces: id } })).json()).id;
    for (const name of ['Moritz', 'Anna']) await users[name].put(`/api/rounds/${match}/genres`, { data: { genres: [], until_match: true } });
    const { tmdb_id } = (await (await users.Anna.get(`/api/rounds/${match}`)).json()).films[0];
    for (const name of ['Moritz', 'Anna']) await users[name].put(`/api/rounds/${match}/vote`, { data: { tmdb_id, yes: true } });
    await look('match', match);
  }
});
