import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';
import { fakePosters, NO_WORKER } from './helpers.mjs';

// Mehrere Nutzer, deshalb der Server mit Anmeldung wie in gruppen.spec.mjs.
const baseURL = `http://127.0.0.1:${process.env.TEST_GROUPS_PORT || '4197'}`;
const as = (name) => ({ 'remote-user': name.toLowerCase(), 'remote-name': name });
test.use({ ...NO_WORKER, baseURL, extraHTTPHeaders: as('Moritz') });

const NAMES = ['Moritz', 'Anna', 'Ben'];
let users;
let ids;
async function endFriendships(name) {
  const all = await (await users[name].get('/api/friends')).json();
  for (const p of [...all.friends, ...all.incoming, ...all.outgoing]) await users[name].delete(`/api/friends/${p.id}`);
}
test.beforeEach(async ({ page, playwright }) => {
  await fakePosters(page);
  users = {};
  ids = {};
  for (const name of NAMES) {
    users[name] = await playwright.request.newContext({ baseURL, extraHTTPHeaders: as(name) });
    await endFriendships(name);
    for (const g of (await (await users[name].get('/api/groups')).json()).groups) await (g.is_owner ? users[name].delete(`/api/groups/${g.id}`) : users[name].post(`/api/groups/${g.id}/leave`));
    for (const path of ['/api/diary', '/api/watchlist']) for (const { id } of await (await users[name].get(path)).json()) await users[name].delete(`${path}/${id}`);
  }
  for (const name of ['Moritz', 'Anna']) for (const p of (await (await users[name].get('/api/friends')).json()).people) ids[p.name] = p.id;
});
// Andere Tests nutzen denselben Server: Eine offene Anfrage stünde dort über der Sammlung.
test.afterEach(async () => {
  for (const name of NAMES) await endFriendships(name);
  await Promise.all(Object.values(users).map((u) => u.dispose()));
});

const log = (name, tmdb_id, watched_on, extra = {}) => users[name].post('/api/diary', { data: { kind: 'film', tmdb_id, watched_on, ...extra } });
const ask = (from, to) => users[from].post('/api/friends', { data: { user_id: ids[to] } });
const befriend = async (a, b) => { await ask(a, b); await ask(b, a); };
const section = (page, name) => page.locator('section', { has: page.getByRole('heading', { name, exact: true }) });
const settled = (page) => expect.poll(() => page.evaluate(() => document.getAnimations().length)).toBe(0);

test('Fragen, warten, nach der Zusage Gesehenes und Sterne sehen und vormerken', async ({ page }) => {
  await log('Anna', 949, '2026-01-02', { rating: 9, note: 'geheim' });
  await log('Anna', 603, '2026-01-01', { rating: 6 });
  await log('Moritz', 949, '2025-05-05', { rating: 7 });
  await page.goto('/#/');
  await page.locator('.nav-tabs').getByRole('link', { name: 'Freunde' }).click();
  await expect(page.getByText('Noch keine Freunde')).toBeVisible();
  await expect(page.locator('#back')).toBeHidden();
  await page.getByRole('button', { name: 'Freund hinzufügen' }).click();
  await page.getByRole('button', { name: 'Anna fragen' }).click();
  await expect(section(page, 'Deine Freunde')).toContainText('Wartet auf Antwort');
  await expect(page.locator('#main')).not.toContainText('Heat');

  await users.Anna.post(`/api/friends/${ids.Moritz}/accept`);
  await page.reload();
  const feed = section(page, 'Zuletzt gesehen').locator('.list-row');
  await expect(feed).toHaveCount(2);
  await expect(feed.first()).toContainText('Heat');
  await expect(feed.first()).toContainText('Anna · 2. Januar 2026');
  await expect(feed.first()).toContainText('Du: 3,5 ★');
  await expect(feed.first().locator('.stars-text')).toHaveText('4,5 ★');
  await expect(feed.first().getByRole('button')).toHaveCount(0);
  await expect(page.locator('#main')).not.toContainText('geheim');
  await feed.nth(1).getByRole('button', { name: 'vormerken' }).click();
  await expect(feed.nth(1)).toContainText('Auf deiner Watchlist');
  expect(await (await users.Moritz.get('/api/watchlist')).json()).toHaveLength(1);

  await section(page, 'Deine Freunde').getByRole('link', { name: 'Anna' }).click();
  await expect(page.locator('h1')).toHaveText('Anna');
  await expect(page.locator('#back a')).toHaveText('← Freunde');
  await page.getByRole('button', { name: 'Nicht mehr teilen' }).click();
  await page.getByRole('alertdialog').getByRole('button', { name: 'Nicht mehr teilen' }).click();
  await expect(page.getByText('Noch keine Freunde')).toBeVisible();
  expect((await users.Anna.get(`/api/friends/${ids.Moritz}`)).status()).toBe(404);
});

test('Anfrage steht über der Sammlung und unter „Neu für dich“, annehmen und ablehnen', async ({ page }) => {
  await ask('Anna', 'Moritz');
  await ask('Ben', 'Moritz');
  await page.goto('/#/');
  await expect(page.locator('.news-hint')).toContainText('Anfrage von Anna');
  await page.locator('.news-hint').getByRole('link', { name: 'Ansehen' }).click();
  await page.getByRole('button', { name: 'Anfrage von Anna annehmen' }).click();
  await expect(section(page, 'Deine Freunde')).toContainText('Anna');
  await page.goto('/#/neu');
  await expect(section(page, 'Anfragen').locator('.list-row')).toHaveCount(1);
  await page.getByRole('button', { name: 'Anfrage von Ben ablehnen' }).click();
  await expect(page.getByText('Nichts Neues')).toBeVisible();
  const all = await (await users.Moritz.get('/api/friends')).json();
  expect([all.friends.map((f) => f.name), all.incoming]).toEqual([['Anna'], []]);
});

test('Seite eines Freundes: jeder Titel einmal, nach Sternen, Art und Jahr', async ({ page }) => {
  await befriend('Moritz', 'Anna');
  await log('Anna', 949, '2025-01-01', { rating: 10 });
  await log('Anna', 949, '2026-01-03');
  await log('Anna', 603, '2026-01-04', { rating: 5 });
  await log('Anna', 1396, '2026-01-05', { kind: 'serie', season: 1, rating: 8 });
  await page.goto(`/#/freund/${ids.Anna}`);
  const titles = page.locator('#main .list-row .list-row-title');
  await expect(titles).toHaveText(['Breaking Bad', 'Matrix', 'Heat']);
  await expect(page.locator('#main .list-row').first()).toContainText('Staffel 1');
  await page.getByRole('button', { name: 'Beste Sterne' }).click();
  await expect(titles).toHaveText(['Heat', 'Breaking Bad', 'Matrix']);
  await page.getByRole('button', { name: 'Filme', exact: true }).click();
  await expect(titles).toHaveText(['Heat', 'Matrix']);
  await page.getByLabel('Jahr').selectOption('2025');
  await expect(titles).toHaveText(['Heat']);
  await page.locator('#main .list-row a').click();
  await page.locator('#back a').click();
  await expect(titles).toHaveText(['Heat']);
});

test('Am Handy unter „Mehr“, die Gruppen liegen darunter', async ({ page }) => {
  await users.Anna.post('/api/groups', { data: { name: 'Kino', invite: [ids.Moritz] } });
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/#/mehr');
  await expect(page.locator('#main').getByRole('link', { name: 'Gruppen' })).toHaveCount(0);
  await page.locator('#main').getByRole('link', { name: 'Freunde' }).click();
  await expect(page.locator('.bottom-nav a[aria-current]')).toHaveText('Mehr');
  await expect(page.locator('#back a')).toHaveText('← Mehr');
  await expect(section(page, 'Gruppen')).toContainText('Anna lädt dich ein');
  await page.getByRole('link', { name: 'Alle Gruppen' }).click();
  await expect(page.locator('#back a')).toHaveText('← Freunde');
});

test('Volle Seiten halten die Designregeln ein, Tag, Nacht und Bunt', async ({ page }) => {
  await befriend('Moritz', 'Anna');
  await ask('Ben', 'Moritz');
  await users.Anna.post('/api/groups', { data: { name: 'Kino', invite: [ids.Moritz] } });
  await Promise.all([949, 603, 582, 19, 78, 335984, 832, 129].map((id, i) => log('Anna', id, `2026-01-0${i + 1}`, { rating: i + 2 })));
  await Promise.all([1, 2, 3, 4].map((season) => log('Anna', 1396, '2025-12-01', { kind: 'serie', season, rating: 9 })));
  await log('Moritz', 949, '2026-01-01', { rating: 9 });
  for (const mode of ['day', 'night', 'bunt']) {
    await page.goto('/#/settings/darstellung');
    await page.getByRole('button', { name: { day: 'Tag', night: 'Nacht', bunt: 'Bunt' }[mode], exact: true }).click();
    for (const width of [320, 390, 820, 1024, 1280]) {
      await page.setViewportSize({ width, height: 844 });
      await page.goto('/#/freunde');
      await expect(section(page, 'Zuletzt gesehen').locator('.list-row')).toHaveCount(10);
      await settled(page);
      expect(await designProblems(page), `${mode} ${width}`).toEqual([]);
      await page.goto(`/#/freund/${ids.Anna}`);
      await expect(page.locator('#main .list-row').first()).toBeVisible();
      await settled(page);
      expect(await designProblems(page), `${mode} ${width} Anna`).toEqual([]);
    }
  }
  await page.goto('/#/freunde');
  await page.getByRole('button', { name: 'Ältere anzeigen' }).click();
  await expect(section(page, 'Zuletzt gesehen').locator('.list-row')).toHaveCount(12);
  await page.getByRole('button', { name: 'Freund hinzufügen' }).click();
  await settled(page);
  expect(await designProblems(page)).toEqual([]);
});
