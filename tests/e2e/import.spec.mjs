import { readFile } from 'node:fs/promises';
import { crc32 } from 'node:zlib';
import { expect, test } from '@playwright/test';
import { designProblems } from '../../kit/design.mjs';
import { clear, fakePosters, log, row } from './helpers.mjs';

test.beforeEach(async ({ page, request }) => {
  await fakePosters(page);
  await clear(request);
  await request.delete('/api/import');
});

const IMDB = `Const,Your Rating,Date Rated,Title,Title Type,Year
tt0113277,8,2020-05-01,Heat,Movie,1995
tt0903747,10,2021-01-01,Breaking Bad,TV Series,2008
tt0959621,8,2021-01-01,Pilot,TV Episode,2008
tt7777777,8,2021-01-01,Gibt es nicht,Movie,2008
`;
const DIARY = `Date,Name,Year,Letterboxd URI,Rating,Rewatch,Tags,Watched Date
2025-03-02,Heat,1995,https://boxd.it/a,4.5,,,2025-03-01
2025-04-02,Blade,1982,https://boxd.it/b,4,,,2025-04-01
`;

/** Kleinste gültige ZIP-Datei mit einer unkomprimierten Datei. */
function zip(name, text) {
  const [file, data] = [Buffer.from(name), Buffer.from(text)];
  const common = Buffer.alloc(26);
  common.writeUInt16LE(20, 0);
  common.writeUInt32LE(crc32(data), 10);
  common.writeUInt32LE(data.length, 14);
  common.writeUInt32LE(data.length, 18);
  common.writeUInt16LE(file.length, 22);
  const local = Buffer.concat([Buffer.from('PK\x03\x04'), common, file, data]);
  const central = Buffer.concat([Buffer.from('PK\x01\x02\x14\x00'), common, Buffer.alloc(14), file]);
  const end = Buffer.alloc(18);
  end.writeUInt16LE(1, 4);
  end.writeUInt16LE(1, 6);
  end.writeUInt32LE(central.length, 8);
  end.writeUInt32LE(local.length, 12);
  return Buffer.concat([local, central, Buffer.from('PK\x05\x06'), end]);
}

const file = (name, buffer) => ({ name, mimeType: 'application/octet-stream', buffer: Buffer.from(buffer) });
/** Zeilen der Vorschau. Die Liste der Einstellungen daneben zählt nicht. */
const inBlock = (page) => page.locator('[data-import] .list-row');
const upload = (page, name, buffer) => page.locator('[data-file]').setInputFiles(file(name, buffer));

test('Erst IMDb, dann Letterboxd: Vorschau, Bestätigen, keine Dubletten', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/#/settings/werkzeuge');
  await page.getByRole('heading', { name: 'Import aus Letterboxd und IMDb' }).click();
  await upload(page, 'ratings.csv', IMDB);
  await expect(page.locator('[data-import]')).toContainText('Vorschau für IMDb');
  await expect(inBlock(page).first()).toHaveText(/^2\s*neue Einträge$/);
  await page.getByText('Bei TMDB nicht gefunden (1)').click();
  await expect(page.getByText('Gibt es nicht (2008)')).toBeVisible();
  expect(await designProblems(page)).toEqual([]);
  await page.getByRole('button', { name: 'Übernehmen' }).click();
  await expect(page.getByText('Import fertig: 2 neue Einträge.')).toBeVisible();

  await upload(page, 'letterboxd.zip', zip('diary.csv', DIARY));
  await expect(page.getByText('Titel bekommt die Angaben von Letterboxd')).toBeVisible();
  await page.getByText('Was sich ändert (1)').click();
  await expect(inBlock(page).filter({ hasText: 'Heat' })).toHaveText(/4 ★\s*wird\s*4,5 ★/);
  await page.reload(); // Die Vorschau bleibt, bis man sie übernimmt oder verwirft.
  await page.getByRole('heading', { name: 'Import aus Letterboxd und IMDb' }).click();
  await page.getByLabel('Blade (1982)').selectOption({ label: 'Blade Runner (1982) · Film · TMDB 7,9' });
  expect(await designProblems(page)).toEqual([]);
  await page.getByRole('button', { name: 'Übernehmen' }).click();
  await expect(page.getByText('Import fertig: 1 neuer Eintrag, 1 ersetzt.')).toBeVisible();
  await page.goto('/#/tagebuch');
  await expect(row(page)).toHaveCount(3);
  await expect(row(page).nth(1)).toContainText('4,5 ★');

  await page.goto('/#/import');
  await upload(page, 'letterboxd.zip', zip('diary.csv', DIARY));
  await expect(inBlock(page)).toHaveCount(1);
  await expect(inBlock(page)).toHaveText(/^2\s*schon vorhanden, bleiben$/);
  await page.getByRole('button', { name: 'Verwerfen' }).click();
  await expect(page.getByRole('button', { name: 'Dateien auswählen' })).toBeVisible();
});

test('Mehrere einzelne Dateien, Kritik, IMDb-Watchlist und Serie', async ({ page }) => {
  // Andere Titel als oben: Was dort gelöscht wurde, käme hier nicht zurück.
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/#/import');
  await page.locator('[data-file]').setInputFiles([
    file('diary.csv', `Date,Name,Year,Letterboxd URI,Rating,Rewatch,Tags,Watched Date
2025-03-02,Matrix,1999,https://boxd.it/m,4.5,,,2025-03-01
2025-04-02,Dark,2017,https://boxd.it/k,5,,,2025-04-01
2025-05-02,Zwilling,2017,https://boxd.it/d,4,,,2025-05-01
`),
    file('reviews.csv', `Date,Name,Year,Letterboxd URI,Rating,Rewatch,Review,Tags,Watched Date
2025-03-02,Matrix,1999,https://boxd.it/m,4.5,,"<i>Kaffee</i>, Größe",,2025-03-01
`),
    file('comments.csv', 'Date,Content,Comment\n2025-01-01,https://boxd.it/x,Hallo\n'),
    file('WATCHLIST.csv', `Position,Const,Created,Modified,Description,Title,Title Type,Year,Your Rating,Date Rated
1,tt0083658,2024-05-01,2024-05-01,,Blade Runner,Movie,1982,,
`),
  ]);
  const area = page.locator('[data-import]');
  await expect(area).toContainText('Vorschau für IMDb und Letterboxd');
  await expect(area).toContainText('Kritik wird zur Notiz');
  await expect(area).toContainText('Dafür gibt es in Movies keinen Platz: Kommentare.');
  expect(await designProblems(page)).toEqual([]);
  await page.getByLabel('Zwilling (2017)').selectOption({ label: 'Zwilling (2017) · Serie · TMDB 8,9' });
  await page.getByRole('button', { name: 'Übernehmen' }).click();
  await expect(page.getByText('Import fertig: 3 neue Einträge, 1 vorgemerkt.')).toBeVisible();
  await page.goto('/#/tagebuch');
  await expect(row(page)).toHaveCount(3);
  await expect(row(page).filter({ hasText: 'Zwilling' })).toContainText('Serie');
  await page.goto('/#/titel/film/603');
  await expect(row(page)).toContainText('Kaffee, Größe');
});

test('Falsche Datei wird erklärt', async ({ page }) => {
  await page.goto('/#/import');
  await upload(page, 'foto.csv', 'Hallo');
  await expect(page.getByRole('alert')).toContainText('weder ein Export von Letterboxd');
  expect(await designProblems(page)).toEqual([]);
});

test('Export lädt beide Dateien', async ({ page, request }) => {
  await log(request, { tmdb_id: 949, rating: 9, note: 'privat' });
  await log(request, { kind: 'serie', tmdb_id: 1396 });
  await page.goto('/#/settings/werkzeuge?sec=sec-export');
  const load = async (name) => {
    const download = page.waitForEvent('download');
    await page.getByRole('link', { name, exact: true }).click();
    return readFile(await (await download).path(), 'utf8');
  };
  const all = await load('Alles');
  expect(all).toContain('Breaking Bad');
  expect(all).toContain('privat');
  expect(await load('Für Letterboxd')).toBe('tmdbID,imdbID,Title,Year,Rating,WatchedDate,Rewatch\n949,tt0113277,Heat,1995,4.5,2026-01-02,false\n');
});
