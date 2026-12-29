/** Für Tests mit page.route auf /api: Der Service Worker holt die Daten sonst daran vorbei, je nachdem, wie schnell er startet. */
export const NO_WORKER = { serviceWorkers: 'block' };

const POSTER = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 2 3"><path fill="#144DB3" d="M0 0h2v3H0z"/></svg>';
export const fakePosters = (page) => page.route('https://image.tmdb.org/**', (r) => r.fulfill({ contentType: 'image/svg+xml', body: POSTER }));

export const addButton = (page) => page.getByRole('button', { name: '+ Film' });
export const row = (page) => page.locator('#main .list-row');
/** Plakate der Sammlung, auf Wunsch nur das mit diesem Titel. */
export const card = (page, title) => (title ? page.locator('.wall a').filter({ has: page.getByText(title, { exact: true }) }) : page.locator('.wall a'));

/** Sucht über „+ Film“ und tippt den ersten Treffer an. Gibt den Dialog zum Eintragen zurück. */
export async function pick(page, query) {
  await addButton(page).click();
  await page.getByRole('dialog').getByRole('searchbox').fill(query);
  await page.getByRole('dialog').locator('[data-film="0"]').click();
  return page.getByRole('dialog', { name: 'eintragen' });
}

/** Leert Tagebuch, Watchlist und Jahreslisten, damit ein Test nicht von anderen abhängt. */
export async function clear(request) {
  await request.put('/api/streaming/services', { data: { ids: [] } });
  for (const f of await (await request.get('/api/year-list')).json()) await request.delete(`/api/year-list/${f.list_year}/${f.kind}/${f.tmdb_id}`);
  for (const path of ['/api/diary', '/api/watchlist']) {
    for (const { id } of await (await request.get(path)).json()) await request.delete(`${path}/${id}`);
  }
}

export const log = (request, data) => request.post('/api/diary', { data: { kind: 'film', watched_on: '2026-01-02', ...data } });
