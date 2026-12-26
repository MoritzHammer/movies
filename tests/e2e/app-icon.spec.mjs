import { readFileSync } from 'node:fs';
import { expect, test } from '@playwright/test';

// Das Handy holt Icon und Manifest ohne Anmeldung. Der Proxy muss genau diese Adressen durchlassen, sonst fehlt das Icon.
test('App-Icon und Manifest sind ohne Anmeldung erreichbar, alles andere nicht', async ({ request }) => {
  const conf = readFileSync(new URL('../../deploy/nginx-authelia.conf', import.meta.url), 'utf8');
  const open = new RegExp(conf.match(/^location ~ (\S+) \{/m)[1]);

  const page = await (await request.get('/')).text();
  const href = (rel) => page.match(new RegExp(`<link rel="${rel}" href="([^"]+)"`))[1];
  const manifest = href('manifest');
  const { icons } = await (await request.get(manifest)).json();
  for (const url of [href('apple-touch-icon'), ...icons.map((i) => i.src)]) {
    expect(url).toMatch(open);
    const res = await request.get(url);
    expect(res.status()).toBe(200);
    expect(res.headers()['content-type']).toBe('image/png');
  }
  expect(manifest).toMatch(open);
  for (const url of ['/', '/api/diary', '/js/app.js', '/sw.js']) expect(url).not.toMatch(open);
});
