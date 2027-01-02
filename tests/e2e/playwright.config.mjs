import { mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { defineConfig } from '@playwright/test';

const PORT = process.env.TEST_PORT || '4190';
const TMDB_PORT = process.env.TEST_TMDB_PORT || '4191';
const JELLYFIN_PORT = process.env.TEST_JELLYFIN_PORT || '4192';
const LETTERBOXD_PORT = process.env.TEST_LETTERBOXD_PORT || '4193';
const NTFY_PORT = process.env.TEST_NTFY_PORT || '4195';
const XTREAM_PORT = process.env.TEST_XTREAM_PORT || '4196';
const GROUPS_PORT = process.env.TEST_GROUPS_PORT || '4197';
const OMDB_PORT = process.env.TEST_OMDB_PORT || '4194';
// Testet das echte Programm mit leerer Datenbank. Nachgebaut sind nur TMDB, Jellyfin, Letterboxd, OMDb, ntfy und der IPTV-Anbieter.
export default defineConfig({
  testDir: '.',
  globalSetup: './welcome-done.mjs',
  workers: 1,
  use: { baseURL: `http://127.0.0.1:${PORT}`, locale: 'de-DE', launchOptions: { executablePath: process.env.CHROME_BIN || undefined } },
  webServer: [{
    command: `node fake-tmdb.mjs ${TMDB_PORT}`, url: `http://127.0.0.1:${TMDB_PORT}/`, reuseExistingServer: false,
  }, {
    command: `node fake-jellyfin.mjs ${JELLYFIN_PORT}`, url: `http://127.0.0.1:${JELLYFIN_PORT}/`, reuseExistingServer: false,
  }, {
    command: `node fake-letterboxd.mjs ${LETTERBOXD_PORT}`, url: `http://127.0.0.1:${LETTERBOXD_PORT}/`, reuseExistingServer: false,
  }, {
    command: `node fake-omdb.mjs ${OMDB_PORT}`, url: `http://127.0.0.1:${OMDB_PORT}/`, reuseExistingServer: false,
  }, {
    command: `node fake-ntfy.mjs ${NTFY_PORT}`, url: `http://127.0.0.1:${NTFY_PORT}/`, reuseExistingServer: false,
  }, {
    command: `node fake-xtream.mjs ${XTREAM_PORT}`, url: `http://127.0.0.1:${XTREAM_PORT}/`, reuseExistingServer: false,
  }, {
    command: 'cargo run', cwd: '../..', url: `http://127.0.0.1:${PORT}/health`, timeout: 600_000, reuseExistingServer: false,
    env: { AUTH_MODE: 'none', TMDB_API_URL: `http://127.0.0.1:${TMDB_PORT}`, TMDB_IMAGE_URL: `http://127.0.0.1:${TMDB_PORT}`, TMDB_API_KEY: 'test', JELLYSEERR_URL: 'https://anfragen.example', JELLYFIN_URL: `http://127.0.0.1:${JELLYFIN_PORT}`, JELLYFIN_CACHE_SECONDS: '0', LETTERBOXD_URL: `http://127.0.0.1:${LETTERBOXD_PORT}`, OMDB_API_URL: `http://127.0.0.1:${OMDB_PORT}`, OMDB_API_KEY: 'test', NTFY_URL: `http://127.0.0.1:${NTFY_PORT}`, XTREAM_URL: `http://127.0.0.1:${XTREAM_PORT}`, XTREAM_USERNAME: 'moritz', XTREAM_PASSWORD: 'geheim', BIND_ADDR: `127.0.0.1:${PORT}`, DATA_DIR: process.env.TEST_DATA_DIR || mkdtempSync(join(tmpdir(), 'movies-')) },
  }, {
    // Dasselbe Programm mit Anmeldung, für alles, wozu es mehrere Nutzer braucht. Wer fragt, steht in der Kopfzeile remote-user.
    command: 'cargo run', cwd: '../..', url: `http://127.0.0.1:${GROUPS_PORT}/health`, timeout: 600_000, reuseExistingServer: false,
    env: { AUTH_MODE: 'authelia', ADMIN_USER: 'moritz', TRUSTED_PROXIES: '127.0.0.1/32', TMDB_API_URL: `http://127.0.0.1:${TMDB_PORT}`, TMDB_IMAGE_URL: `http://127.0.0.1:${TMDB_PORT}`, TMDB_API_KEY: 'test', LETTERBOXD_URL: `http://127.0.0.1:${LETTERBOXD_PORT}`, BIND_ADDR: `127.0.0.1:${GROUPS_PORT}`, DATA_DIR: mkdtempSync(join(tmpdir(), 'movies-gruppen-')) },
  }],
});
