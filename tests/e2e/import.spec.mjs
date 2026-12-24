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

const upload = (page, name, buffer) => page.locator('[data-file]').setInputFiles({ name, mimeType: 'application/octet-stream', buffer: Buffer.from(buffer) });

test('Erst IMDb, dann Letterboxd: Vorschau, Bestätigen, keine Dubletten', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/#/mehr');
  await page.getByRole('link', { name: 'Import und Export' }).click();
  await upload(page, 'ratings.csv', IMDB);
  await expect(page.locator('[data-import]')).toContainText('Vorschau für IMDb');
  await expect(row(page).first()).toHaveText(/^2\s*neue Einträge$/);
  await page.getByText('Bei TMDB nicht gefunden (1)').click();
  await expect(page.getByText('Gibt es nicht (2008)')).toBeVisible();
  expect(await designProblems(page)).toEqual([]);
  await page.getByRole('button', { name: 'Übernehmen' }).click();
  await expect(page.getByText('Import fertig: 2 neue Einträge.')).toBeVisible();

  await upload(page, 'letterboxd.zip', zip('diary.csv', DIARY));
  await expect(page.getByText('Titel ersetzt die Angaben von IMDb')).toBeVisible();
  await page.getByText('Was sich ändert (1)').click();
  await expect(row(page).filter({ hasText: 'Heat' })).toHaveText(/4 ★\s*wird\s*4,5 ★/);
  await page.reload(); // Die Vorschau bleibt, bis man sie übernimmt oder verwirft.
  await page.getByLabel('Blade (1982)').selectOption({ label: 'Blade Runner (1982) · TMDB 7,9' });
  expect(await designProblems(page)).toEqual([]);
  await page.getByRole('button', { name: 'Übernehmen' }).click();
  await expect(page.getByText('Import fertig: 1 neuer Eintrag, 1 ersetzt.')).toBeVisible();
  await page.goto('/#/tagebuch');
  await expect(row(page)).toHaveCount(3);
  await expect(row(page).nth(1)).toContainText('4,5 ★');

  await page.goto('/#/import');
  await upload(page, 'letterboxd.zip', zip('diary.csv', DIARY));
  await expect(row(page)).toHaveCount(1);
  await expect(row(page)).toHaveText(/^2\s*schon vorhanden, bleiben$/);
  await page.getByRole('button', { name: 'Verwerfen' }).click();
  await expect(page.getByRole('button', { name: 'Datei auswählen' })).toBeVisible();
});

test('Falsche Datei wird erklärt', async ({ page }) => {
  await page.goto('/#/import');
  await upload(page, 'foto.csv', 'Hallo');
  await expect(page.getByRole('alert')).toContainText('weder das ZIP von Letterboxd');
  expect(await designProblems(page)).toEqual([]);
});

test('Export lädt beide Dateien', async ({ page, request }) => {
  await log(request, { tmdb_id: 949, rating: 9, note: 'privat' });
  await log(request, { kind: 'serie', tmdb_id: 1396 });
  await page.goto('/#/import');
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
