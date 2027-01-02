import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';
import { fakePosters, NO_WORKER, pick } from './helpers.mjs';

// Mehrere Nutzer, deshalb der Server mit Anmeldung wie in gruppen.spec.mjs.
const baseURL = `http://127.0.0.1:${process.env.TEST_GROUPS_PORT || '4197'}`;
const as = (name) => ({ 'remote-user': name.toLowerCase(), 'remote-name': name });
test.use({ ...NO_WORKER, baseURL, extraHTTPHeaders: as('Moritz') });

const NAMES = ['Moritz', 'Anna', 'Ben'];
let users;
let ids;
/** Ohne Freunde und Gruppen gibt es auch keine Angebote mehr. */
async function alone(name) {
  const all = await (await users[name].get('/api/friends')).json();
  for (const p of [...all.friends, ...all.incoming, ...all.outgoing]) await users[name].delete(`/api/friends/${p.id}`);
  for (const g of (await (await users[name].get('/api/groups')).json()).groups) await (g.is_owner ? users[name].delete(`/api/groups/${g.id}`) : users[name].post(`/api/groups/${g.id}/leave`));
}
test.beforeEach(async ({ page, playwright }) => {
  await fakePosters(page);
  users = {};
  ids = {};
  for (const name of NAMES) {
    users[name] = await playwright.request.newContext({ baseURL, extraHTTPHeaders: as(name) });
    await alone(name);
    for (const path of ['/api/diary', '/api/watchlist']) for (const { id } of await (await users[name].get(path)).json()) await users[name].delete(`${path}/${id}`);
  }
  for (const name of ['Moritz', 'Anna']) for (const p of (await (await users[name].get('/api/friends')).json()).people) ids[p.name] = p.id;
  // Moritz und Anna sind befreundet, Ben ist mit beiden in einer Gruppe.
  await users.Moritz.post('/api/friends', { data: { user_id: ids.Anna } });
  await users.Anna.post('/api/friends', { data: { user_id: ids.Moritz } });
  const { id } = await (await users.Moritz.post('/api/groups', { data: { name: 'Kino', invite: [ids.Ben] } })).json();
  await users.Ben.post(`/api/groups/${id}/join`);
});
test.afterEach(async () => {
  for (const name of NAMES) {
    for (const { tmdb_id, kind } of await (await users[name].get('/api/watchlist')).json()) await users[name].delete('/api/watchlist/position', { data: { kind, tmdb_id } });
    await alone(name);
  }
  await Promise.all(Object.values(users).map((u) => u.dispose()));
});

const SHOW = '/#/titel/serie/1396';
const at = (name, season, episode, who) => users[name].put('/api/watchlist/position', { data: { kind: 'serie', tmdb_id: 1396, season, episode, ...(who && { with: who.map((w) => ids[w]) }) } });
const become = async (page, name) => { await page.setExtraHTTPHeaders(as(name)); await page.reload(); };
const stand = (page) => page.locator('[data-status="stand"]');
const save = (page) => page.getByRole('dialog').getByRole('button', { name: 'Speichern', exact: true }).click();
const section = (page, name) => page.locator('section', { has: page.getByRole('heading', { name, exact: true }) });

test('Stand mit Anna merken, sie sieht ihn neben ihrem und übernimmt ihn', async ({ page }) => {
  await at('Moritz', 5, 13);
  await at('Anna', 5, 10);
  await page.goto(SHOW);
  await stand(page).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByRole('checkbox')).toHaveCount(2);
  await dialog.getByLabel('Folge').fill('14');
  await dialog.getByLabel('Anna').check();
  await save(page);
  await expect(page.getByText('Stand gemerkt. Anna kann es übernehmen.')).toBeVisible();
  // Beim nächsten Mal ist Anna schon ausgewählt, Ben nicht.
  await stand(page).click();
  await expect(dialog.getByLabel('Anna')).toBeChecked();
  await expect(dialog.getByLabel('Ben')).not.toBeChecked();
  await page.keyboard.press('Escape');

  await become(page, 'Anna');
  const offer = page.getByRole('list', { name: 'Zusammen geschaut' });
  await expect(offer).toContainText('Mit Moritz geschaut?');
  await expect(offer).toContainText('Staffel 5, Folge 14');
  await expect(offer).toContainText('Dein Stand: Staffel 5, Folge 10');
  await expect(stand(page)).toHaveText('Stand: Staffel 5, Folge 10');
  await offer.getByRole('button', { name: 'übernehmen' }).click();
  await expect(stand(page)).toHaveText('Stand: Staffel 5, Folge 14');
  await expect(offer).toHaveCount(0);
  await page.getByRole('button', { name: 'Rückgängig' }).click();
  await expect(stand(page)).toHaveText('Stand: Staffel 5, Folge 10');
  await expect(offer).toContainText('Staffel 5, Folge 14');
});

test('Angebot über der Sammlung: übernehmen, rückgängig und ablehnen ohne Spuren', async ({ page }) => {
  await at('Anna', 2, 5, ['Moritz']);
  await page.goto('/#/');
  const hint = page.locator('.news-hint');
  await expect(hint).toContainText('Breaking Bad mit Anna?');
  await expect(hint).toContainText('Staffel 2, Folge 5');
  const mine = async () => (await (await users.Moritz.get('/api/watchlist')).json()).map((w) => [w.started, w.at_season, w.at_episode]);
  await hint.getByRole('button').click();
  await expect(hint).toHaveCount(0);
  expect(await mine()).toEqual([[true, 2, 5]]);
  // Vorher stand die Serie nirgends, danach auch nicht.
  await page.getByRole('button', { name: 'Rückgängig' }).click();
  await expect(hint).toContainText('Breaking Bad');
  expect(await mine()).toEqual([]);

  await page.goto('/#/neu');
  const rows = section(page, 'Zusammen geschaut').locator('.list-row');
  await rows.getByRole('button', { name: 'ablehnen' }).click();
  await expect(page.getByText('Nichts Neues')).toBeVisible();
  await page.getByRole('button', { name: 'Rückgängig' }).click();
  await expect(rows).toHaveCount(1);
});

test('Gesehenen Film mit Ben eintragen, er gibt eigene Sterne', async ({ page }) => {
  await page.goto('/');
  const dialog = await pick(page, 'heat');
  await dialog.getByLabel('Gesehen am').fill('2026-01-02');
  await dialog.getByRole('checkbox', { name: 'Ben' }).check();
  await save(page);
  await expect(page.getByText('steht im Tagebuch. Ben kann es übernehmen.')).toBeVisible();
  await page.goto('/#/neu');
  await become(page, 'Ben');
  const row = section(page, 'Zusammen geschaut').locator('.list-row');
  await expect(row).toContainText('Mit Moritz: Gesehen am 2. Januar 2026');
  await row.getByRole('button', { name: 'eintragen' }).click();
  await expect(page.getByLabel('Gesehen am')).toHaveValue('2026-01-02');
  await save(page);
  await expect(page.getByText('Nichts Neues')).toBeVisible();
  expect(await (await users.Ben.get('/api/diary')).json()).toMatchObject([{ tmdb_id: 949, watched_on: '2026-01-02', rating: null }]);
});

test('Wer allein ist, sieht keine Auswahl und trägt ein wie immer', async ({ page }) => {
  await alone('Anna');
  await at('Anna', 1, 1);
  await page.setExtraHTTPHeaders(as('Anna'));
  await page.goto(SHOW);
  const asked = page.waitForResponse(/together\/people/);
  await stand(page).click();
  await (await asked).finished();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByText('Zusammen geschaut mit')).toHaveCount(0);
  await dialog.getByLabel('Folge').fill('2');
  await save(page);
  await expect(stand(page)).toHaveText('Stand: Staffel 1, Folge 2');
});

test('Auswahl und Angebote halten die Designregeln ein, Tag, Nacht und Bunt', async ({ page }) => {
  await at('Moritz', 5, 10);
  await at('Anna', 5, 14, ['Moritz']);
  await users.Ben.post('/api/diary', { data: { kind: 'serie', tmdb_id: 1396, season: 4, watched_on: '2026-01-02', with: [ids.Moritz] } });
  await users.Anna.post('/api/diary', { data: { kind: 'film', tmdb_id: 949, watched_on: '2026-01-02', with: [ids.Moritz] } });
  const settled = () => expect.poll(() => page.evaluate(() => document.getAnimations().length)).toBe(0);
  const shot = async (name) => { if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/${name}.png` }); };
  for (const mode of ['day', 'night', 'bunt']) {
    await page.goto('/#/settings/darstellung');
    await page.getByRole('button', { name: { day: 'Tag', night: 'Nacht', bunt: 'Bunt' }[mode], exact: true }).click();
    for (const width of [320, 390, 1280]) {
      await page.setViewportSize({ width, height: 844 });
      for (const [view, count] of [['#/neu', 3], ['#/titel/serie/1396', 2]]) {
        await page.goto(`/${view}`);
        await expect(page.locator('.together-row')).toHaveCount(count);
        await settled();
        expect(await designProblems(page), `${mode} ${width} ${view}`).toEqual([]);
        await shot(`${mode}-${width}-${count}`);
      }
      await stand(page).click();
      await expect(page.getByRole('checkbox')).toHaveCount(2);
      await settled();
      expect(await designProblems(page), `${mode} ${width} Auswahl`).toEqual([]);
      await shot(`${mode}-${width}-dialog`);
      await page.keyboard.press('Escape');
      await page.goto('/#/');
      await expect(page.locator('.news-hint')).toContainText('?');
      await shot(`${mode}-${width}-hint`);
    }
  }
});
