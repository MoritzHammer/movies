import { mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { defineConfig } from '@playwright/test';

const PORT = process.env.TEST_PORT || '4190';
// Testet das echte Programm mit leerer Datenbank, keine nachgebaute API.
export default defineConfig({
  testDir: '.',
  workers: 1,
  use: { baseURL: `http://127.0.0.1:${PORT}`, locale: 'de-DE', launchOptions: { executablePath: process.env.CHROME_BIN || undefined } },
  webServer: {
    command: 'cargo run', cwd: '../..', url: `http://127.0.0.1:${PORT}/health`, timeout: 600_000, reuseExistingServer: false,
    env: { AUTH_MODE: 'none', BIND_ADDR: `127.0.0.1:${PORT}`, DATA_DIR: process.env.TEST_DATA_DIR || mkdtempSync(join(tmpdir(), 'movies-')) },
  },
});
