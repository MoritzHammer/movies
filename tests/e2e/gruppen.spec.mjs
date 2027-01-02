import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';
import { fakePosters, NO_WORKER } from './helpers.mjs';

// Eigener Server mit Anmeldung, weil es hier mehrere Nutzer braucht.
const baseURL = `http://127.0.0.1:${process.env.TEST_GROUPS_PORT || '4197'}`;
const as = (name) => ({ 'remote-user': name.toLowerCase(), 'remote-name': name });
test.use({ ...NO_WORKER, baseURL, extraHTTPHeaders: as('Moritz') });

let users;
let ids;
test.beforeEach(async ({ page, playwright }) => {
  await fakePosters(page);
  users = {};
  ids = {};
  for (const name of ['Moritz', 'Anna', 'Ben']) {
    users[name] = await playwright.request.newContext({ baseURL, extraHTTPHeaders: as(name) });
    for (const g of (await (await users[name].get('/api/groups')).json()).groups) await (g.is_owner ? users[name].delete(`/api/groups/${g.id}`) : users[name].post(`/api/groups/${g.id}/leave`));
    for (const { id } of await (await users[name].get('/api/watchlist')).json()) await users[name].delete(`/api/watchlist/${id}`);
  }
  for (const name of ['Moritz', 'Anna']) for (const p of (await (await users[name].get('/api/groups')).json()).people) ids[p.name] = p.id;
});
test.afterEach(() => Promise.all(Object.values(users).map((u) => u.dispose())));

const want = (name, ...films) => Promise.all(films.map((tmdb_id) => users[name].post('/api/watchlist', { data: { kind: 'film', tmdb_id } })));
/** Gruppe von wem, alle Genannten haben schon zugesagt. */
async function group(owner, ...members) {
  const { id } = await (await users[owner].post('/api/groups', { data: { name: 'Filmabend', invite: members.map((m) => ids[m]) } })).json();
  for (const m of members) await users[m].post(`/api/groups/${id}/join`);
  return id;
}
const section = (page, name) => page.locator('section', { has: page.getByRole('heading', { name, exact: true }) });

test('Gruppe anlegen, einladen, gemeinsamen Titel finden und vormerken', async ({ page }) => {
  await want('Moritz', 949, 603);
  await want('Anna', 949, 78);
  await page.goto('/#/gruppen');
  await expect(page.getByText('Noch keine Gruppe')).toBeVisible();
  await page.getByRole('button', { name: 'Neue Gruppe' }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByLabel('Name').fill('Filmabend');
  await dialog.getByLabel('Anna').check();
  await dialog.getByRole('button', { name: 'Anlegen' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Filmabend');
  await expect(page.getByText('Sobald jemand zusagt')).toBeVisible();

  const id = page.url().split('/').at(-1);
  await users.Anna.post(`/api/groups/${id}/join`);
  await page.reload();
  await expect(section(page, 'Wollt ihr beide').locator('.wall a')).toHaveText(/Heat/);
  await expect(section(page, 'Hast du vorgemerkt').locator('.wall a')).toHaveText(/Matrix/);
  const others = section(page, 'Wollen andere');
  await expect(others.locator('.list-row')).toContainText(['Blade Runner']);
  await expect(others).toContainText('Anna');
  await others.getByRole('button', { name: '„Blade Runner“ auch vormerken' }).click();
  await expect(section(page, 'Wollt ihr beide').locator('.wall a')).toHaveCount(2);
  await expect(others).toHaveCount(0);

  await section(page, 'Wollt ihr beide').locator('.wall a').first().click();
  await expect(page.locator('#back')).toContainText('Gruppe');
  await page.locator('#back a').click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Filmabend');
});

test('Einladung steht über der Sammlung, ablehnen geht rückgängig, zusagen zeigt die Liste', async ({ page }) => {
  await want('Anna', 949);
  const { id } = await (await users.Anna.post('/api/groups', { data: { name: 'Kino', invite: [ids.Moritz] } })).json();
  await page.goto('/#/');
  await expect(page.locator('.news-hint')).toContainText('Einladung: Kino');
  await page.locator('.news-hint').getByRole('link', { name: 'Ansehen' }).click();
  await expect(page.locator('#main')).toContainText('Anna lädt dich ein');
  await expect(page.locator('#main')).not.toContainText('Heat');
  expect(await designProblems(page)).toEqual([]);

  await page.getByRole('button', { name: 'Ablehnen' }).click();
  await expect(page.getByText('Noch keine Gruppe')).toBeVisible();
  await page.getByRole('button', { name: 'Rückgängig' }).click();
  await page.getByRole('button', { name: 'Mitmachen' }).click();
  await expect(section(page, 'Wollen andere')).toContainText('Heat');

  await page.goto('/#/neu');
  await expect(page.locator('#main')).not.toContainText('Kino');
  // Verlassen wirkt sofort, auch für die anderen.
  await page.goto(`/#/gruppe/${id}`);
  await page.getByRole('button', { name: 'Mitglieder' }).click();
  await page.getByRole('button', { name: 'Gruppe verlassen' }).click();
  await expect(page.getByText('Noch keine Gruppe')).toBeVisible();
  expect((await (await users.Anna.get(`/api/groups/${id}`)).json()).people).toHaveLength(1);
});

test('Verwalten: einladen, umbenennen, entfernen, löschen und zurückholen', async ({ page }) => {
  const id = await group('Moritz', 'Anna');
  await page.goto(`/#/gruppe/${id}`);
  await page.getByRole('button', { name: 'Mitglieder' }).click();
  const dialog = page.getByRole('dialog', { name: 'Mitglieder' });
  await dialog.getByRole('button', { name: '+ Ben' }).click();
  await expect(dialog.locator('.list-row', { hasText: 'Ben' })).toContainText('Eingeladen');
  await dialog.getByLabel('Name der Gruppe').fill('Sonntagskino');
  await dialog.getByRole('button', { name: 'Umbenennen' }).click();
  await expect(page.locator('h1')).toHaveText('Sonntagskino');
  // Eine offene Einladung geht ohne Rückfrage weg, wer schon dabei ist, nur mit.
  await dialog.getByRole('button', { name: 'Ben entfernen' }).click();
  await expect(dialog.getByRole('button', { name: '+ Ben' })).toBeVisible();
  await dialog.getByRole('button', { name: 'Anna entfernen' }).click();
  await page.getByRole('alertdialog').getByRole('button', { name: 'Entfernen' }).click();
  await expect(dialog.locator('.list-row')).toHaveCount(1);
  expect((await users.Anna.get(`/api/groups/${id}`)).status()).toBe(404);

  await dialog.getByRole('button', { name: 'Gruppe löschen' }).click();
  await expect(page.getByText('Noch keine Gruppe')).toBeVisible();
  await page.getByRole('button', { name: 'Rückgängig' }).click();
  await expect(page.locator('h1')).toHaveText('Sonntagskino');
});

test('Volle Gruppe und Dialoge halten die Designregeln ein, Tag, Nacht und Bunt', async ({ page }) => {
  await want('Moritz', 949, 603, 582, 19);
  await want('Anna', 949, 603, 78, 335984, 1);
  await want('Ben', 949, 582, 832, 129);
  const id = await group('Moritz', 'Anna', 'Ben');
  const settled = () => expect.poll(() => page.evaluate(() => document.getAnimations().length)).toBe(0);
  for (const mode of ['day', 'night', 'bunt']) {
    for (const width of [320, 390, 1280]) {
      await page.setViewportSize({ width, height: 844 });
      await page.goto('/#/settings/darstellung');
      await page.getByRole('button', { name: { day: 'Tag', night: 'Nacht', bunt: 'Bunt' }[mode], exact: true }).click();
      await page.goto(`/#/gruppe/${id}`);
      await expect(section(page, 'Wollt ihr alle').locator('.wall a')).toHaveCount(1);
      await expect(section(page, 'Hast du vorgemerkt').locator('.badge')).toHaveText(['2 von 3', '2 von 3']);
      await settled();
      expect(await designProblems(page), `${mode} ${width}`).toEqual([]);
      await page.getByRole('button', { name: 'Mitglieder' }).click();
      await settled();
      expect(await designProblems(page), `${mode} ${width} Mitglieder`).toEqual([]);
      await page.keyboard.press('Escape');
      await page.goto('/#/gruppen');
      await page.getByRole('button', { name: 'Neue Gruppe' }).click();
      await settled();
      expect(await designProblems(page), `${mode} ${width} Neue Gruppe`).toEqual([]);
      await page.keyboard.press('Escape');
    }
  }
});

test('Einstellungen: Jeder sieht sein Konto, Sicherungen nur der Admin', async ({ page }) => {
  for (const [name, admin] of [['Moritz', true], ['Anna', false]]) {
    const me = await (await users[name].get('/api/me')).json();
    expect([me.display_name, me.is_admin]).toEqual([name, admin]);
    expect((await users[name].get('/api/admin/backups')).status()).toBe(admin ? 200 : 403);
  }
  await page.goto('/#/settings');
  await expect(page.getByRole('link', { name: 'Verwaltung' })).toBeVisible();
  await page.setExtraHTTPHeaders(as('Anna'));
  await page.reload();
  await expect(page.getByText('Angemeldet als Anna')).toBeVisible();
  await expect(page.getByRole('link', { name: 'Verwaltung' })).toHaveCount(0);
});

test('Einladung und eigene Gruppe sind schmale Zeilen mit kleinem Pfeil', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await users.Anna.post('/api/groups', { data: { name: 'Nicer3er', invite: [ids.Moritz] } });
  await group('Moritz');
  for (const [view, names] of [['#/gruppen', ['Einladungen', 'Deine Gruppen']], ['#/neu', ['Einladungen']]]) {
    await page.goto(`/${view}`);
    for (const name of names) {
      const row = section(page, name).locator('.list-row');
      await expect(row).toHaveCount(1);
      const arrow = await row.locator('svg').boundingBox();
      expect(arrow.width, `${view}, ${name}`).toBeLessThanOrEqual(24);
      expect((await row.boundingBox()).height, `${view}, ${name}`).toBeLessThan(90);
    }
    expect(await designProblems(page)).toEqual([]);
  }
});
