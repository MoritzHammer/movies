// Prüft, ob Impressum und Datenschutzerklärung da sind und zum Code passen. Zwei Teile:
//   checkLegal(app)   liest den Code, läuft in check.mjs mit
//   legalTests(…)     misst im Browser, was die App wirklich lädt und speichert, läuft in den Browser-Tests
// Die Angaben stehen in src/legal.json, Aufbau siehe README des Kits. Das ersetzt keine Rechtsberatung.
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { dirname, join, relative, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
/** In einer App, in einer Hugo-Seite und im Kit selbst. */
const KIT_FACTS = ['rust/src/legal-kit.json', 'legal-kit.json', '../rust/src/legal-kit.json'].map((p) => join(HERE, p)).find(existsSync);
const kitFacts = () => JSON.parse(readFileSync(KIT_FACTS, 'utf8'));
const BASES = ['vertrag', 'interesse', 'einwilligung', 'pflicht'];
/** Auswertung, Werbung und fremde Schriften: nur mit Einwilligung erlaubt, und die fragt das Kit nicht ab. */
const TRACKERS = ['google-analytics.com', 'googletagmanager.com', 'doubleclick.net', 'googlesyndication.com', 'fonts.googleapis.com', 'fonts.gstatic.com', 'connect.facebook.net', 'hotjar.com', 'clarity.ms', 'segment.io', 'mixpanel.com'];
/** Beispiele, Namensräume und das eigene Netz: Dorthin überträgt niemand etwas. */
const HARMLESS = /(^|\.)(example(\.(org|com|net))?|beispiel\.de|w3\.org|purl\.org|localhost)$|^[\d.]+$/;

const within = (host, known) => host === known || host.endsWith(`.${known}`);
const fits = (key, pattern) => (pattern.endsWith('*') ? key.startsWith(pattern.slice(0, -1)) : key === pattern);
const filled = (v) => typeof v === 'string' && v.trim().length > 2 && !/TODO|FIXME|Muster(mann|frau|stra)/i.test(v);

function files(dir, out = []) {
  if (!existsSync(dir)) return out;
  for (const e of readdirSync(dir, { withFileTypes: true })) {
    if (['node_modules', 'target', '.git'].includes(e.name)) continue;
    const p = join(dir, e.name);
    if (e.isDirectory()) files(p, out); else out.push(p);
  }
  return out;
}

/** Tabellen mit Bezug zu einem Nutzer, nachdem alle Migrationen gelaufen sind. */
export function personalTables(sqls) {
  const tables = new Map();
  const name = '["`[]?(\\w+)["`\\]]?';
  const step = new RegExp(`create\\s+table\\s+(?:if\\s+not\\s+exists\\s+)?${name}\\s*\\(([^;]*)|drop\\s+table\\s+(?:if\\s+exists\\s+)?${name}|alter\\s+table\\s+${name}\\s+(?:rename\\s+to\\s+${name}|add\\s+(?:column\\s+)?([^;]*))`, 'gi');
  const personal = (body) => /\buser_id\b|references\s+["`[]?users\b/i.test(body);
  for (const sql of sqls) {
    for (const [, made, body, gone, old, renamed, added] of sql.replace(/--[^\n]*/g, '').matchAll(step)) {
      if (made) { if (!tables.has(made)) tables.set(made, personal(body)); }
      else if (gone) tables.delete(gone);
      else if (renamed) { tables.set(renamed, tables.get(old) ?? false); tables.delete(old); }
      else if (added && personal(added)) tables.set(old, true);
    }
  }
  return { all: new Set(tables.keys()), personal: [...tables].filter(([t, p]) => p && t !== 'users').map(([t]) => t) };
}

/** Fremde Adressen in einer Datei, ohne Kommentare und ohne Links, auf die erst der Nutzer tippt. */
export function foreignHosts(ext, text) {
  const out = [];
  text.split('\n').forEach((line, i) => {
    if (/^\s*(\/\/|\*|\/\*|<!--)/.test(line) || /kit-ok:\s*\S/.test(line)) return;
    for (const m of line.matchAll(/https?:\/\/([a-z0-9-]+(?:\.[a-z0-9-]+)*\.[a-z]{2,})(?![\w.-]*@)/gi)) {
      if (ext !== 'rs' && /<a\b[^>]*\bhref=["']?$/i.test(line.slice(0, m.index))) continue;
      if (!HARMLESS.test(m[1].toLowerCase())) out.push({ host: m[1].toLowerCase(), line: i + 1 });
    }
  });
  return out;
}

/** Namen, unter denen ein Skript etwas auf dem Gerät ablegt. Zusammengesetzte Namen findet erst legalTests. */
export function storedKeys(text) {
  const out = new Set();
  const literal = (raw) => {
    const direct = /^\s*(['"`])([\w.:-]+)(\1|\$\{)/.exec(raw);
    if (direct) return direct[2];
    const id = /^\s*([A-Za-z_$][\w$]*)\s*[,)]/.exec(raw);
    return id ? new RegExp(`\\b(?:const|let|var)\\s+${id[1].replaceAll('$', '\\$')}\\s*=\\s*(['"\`])([\\w.:-]+)\\1`).exec(text)?.[2] : undefined;
  };
  for (const m of text.matchAll(/(?:Storage\.setItem|indexedDB\.open|caches\.open)\(/g)) {
    const key = literal(text.slice(m.index + m[0].length, m.index + m[0].length + 120));
    if (key) out.add(key);
  }
  return [...out];
}

/** Aufbau von legal.json. Den Rest prüft der Server beim Start. */
export function checkFacts(facts) {
  const out = [];
  const need = (entry, where, fields) => { for (const f of fields) if (!filled(entry?.[f])) out.push(`${where}: „${f}“ fehlt oder ist ein Platzhalter.`); };
  if (typeof facts.public !== 'boolean') out.push('„public“ fehlt: true, wenn es Seiten ohne Anmeldung gibt, sonst false.');
  if (!facts.data?.length) out.push('„data“ ist leer. Was speichert die App über ihre Nutzer?');
  for (const d of facts.data ?? []) {
    need(d, `data „${d.what}“`, ['what', 'why', 'keep']);
    if (!BASES.includes(d.basis)) out.push(`data „${d.what}“: „basis“ muss ${BASES.join(', ')} sein.`);
  }
  for (const s of facts.services ?? []) {
    need(s, `services „${s.name}“`, ['name', 'who', 'where', 'why', 'gets']);
    if (!s.hosts?.length) out.push(`services „${s.name}“: „hosts“ fehlt.`);
    if (!['server', 'browser'].includes(s.from)) out.push(`services „${s.name}“: „from“ muss server oder browser sein.`);
    if (s.from === 'browser') need(s, `services „${s.name}“, der Browser verrät dort die IP-Adresse`, ['reason']);
    for (const host of s.hosts ?? []) if (TRACKERS.some((t) => within(host, t))) out.push(`services „${s.name}“: ${host} braucht eine Einwilligung und gehört nicht in die App.`);
  }
  for (const s of facts.storage ?? []) need(s, `storage „${s.key}“`, ['key', 'why']);
  need(facts.rights, 'rights, wo man Daten mitnimmt und löscht', ['export', 'delete']);
  return out;
}

const callsTests = (app) => files(join(app, 'tests')).some((p) => /\.m?js$/.test(p) && /\blegalTests\s*\(/.test(readFileSync(p, 'utf8')));
const hasLinks = (text) => /impressum/i.test(text) && /datenschutz/i.test(text);

/** Rust-Code ohne Tests: eigene Testdateien und alles ab #[cfg(test)] vor einem Modul mit Inhalt. */
const isTest = (rel) => /(^|\/)(tests?|testing|test_support)(\.rs|\/)/.test(rel);
const withoutTests = (text) => text.split(/#\[cfg\(test\)\]\s*mod\s+\w+\s*\{/)[0];

export function checkLegal(app) {
  const path = join(app, 'src/legal.json');
  if (!existsSync(path)) return ['src/legal.json fehlt: Was speichert die App, wohin gibt sie Daten? Vorbild ist template/src/legal.json im Kit.'];
  let facts;
  try { facts = JSON.parse(readFileSync(path, 'utf8')); } catch (err) { return [`src/legal.json ist kein gültiges JSON: ${err.message}`]; }
  const out = checkFacts(facts).map((m) => `src/legal.json: ${m}`);
  const list = (key) => (Array.isArray(facts[key]) ? facts[key] : []);

  const code = ['src', 'web'].flatMap((d) => files(join(app, d))).map((p) => [relative(app, p).split(sep).join('/'), p])
    .filter(([rel]) => /\.(rs|js|css|html)$/.test(rel) && !rel.startsWith('web/kit/') && !isTest(rel))
    .map(([rel, p]) => ({ rel, ext: rel.split('.').pop(), text: withoutTests(readFileSync(p, 'utf8')) }));
  const rust = code.filter((f) => f.ext === 'rs').map((f) => f.text).join('\n');

  // Seiten ohne Anmeldung: data-guest trägt jede, siehe RULES.md.
  const guests = code.filter((f) => /<html\b[^>]*\bdata-guest/.test(f.text));
  for (const g of guests) if (!hasLinks(g.text)) out.push(`${g.rel}: Seite ohne Anmeldung, aber ohne Links zu Impressum und Datenschutz.`);
  const shares = /\bShares::new\(|\bshare_page::html\(/.test(rust);
  if ((guests.length || shares) && facts.public === false) out.push('src/legal.json: „public“ ist false, es gibt aber Seiten ohne Anmeldung.');
  for (const [name, on] of [['shares', shares], ['notify', /\bNotify::new\(/.test(rust)]]) {
    if (on && !list('uses').includes(name)) out.push(`src/legal.json: „${name}“ fehlt in „uses“, die App nutzt den Baustein.`);
  }
  if (!/\bLegal::new\(|\blegal_page::|\bFacts::parse\(/.test(rust)) out.push('src/: Impressum und Datenschutz liefert niemand aus. Legal::new einbinden, siehe README des Kits.');

  // Wohin gehen Daten?
  const hosts = [...list('services').flatMap((s) => s.hosts ?? []), ...list('links')];
  const seen = new Set();
  for (const { rel, ext, text } of code) {
    for (const { host, line } of foreignHosts(ext, text)) {
      if (seen.has(host)) continue; // eine Meldung je Adresse
      seen.add(host);
      if (TRACKERS.some((t) => within(host, t))) out.push(`${rel}:${line}  ${host} braucht eine Einwilligung und gehört nicht in die App.`);
      else if (!hosts.some((h) => within(host, h))) out.push(`${rel}:${line}  ${host} steht nicht in src/legal.json: unter „services“, wenn die App etwas dorthin überträgt, sonst unter „links“.`);
    }
  }

  // Was liegt auf dem Gerät?
  const known = [...list('storage'), ...kitFacts().storage].map((s) => s.key);
  for (const { rel, ext, text } of code.filter((f) => f.ext === 'js')) {
    for (const key of storedKeys(text)) if (!known.some((k) => fits(key, k))) out.push(`${rel}: speichert „${key}“ auf dem Gerät, in src/legal.json fehlt es unter „storage“.`);
    if (ext === 'js' && /document\.cookie\s*=/.test(text) && !list('storage').some((s) => s.kind === 'cookie')) out.push(`${rel}: setzt ein Cookie, in src/legal.json fehlt es unter „storage“ mit "kind": "cookie".`);
  }
  if (/\bSET_COOKIE\b|["']set-cookie["']/i.test(rust) && !list('storage').some((s) => s.kind === 'cookie')) out.push('src/: setzt ein Cookie, in src/legal.json fehlt es unter „storage“ mit "kind": "cookie".');

  // Was liegt am Server?
  const migrations = files(join(app, 'migrations')).filter((p) => p.endsWith('.sql')).sort();
  const { all, personal } = personalTables(migrations.map((p) => readFileSync(p, 'utf8')));
  const described = new Set(list('data').flatMap((d) => d.tables ?? []));
  for (const t of personal) if (!described.has(t)) out.push(`migrations/: Tabelle ${t} gehört zu einem Nutzer, steht in src/legal.json aber bei keinem Eintrag unter „tables“.`);
  for (const t of described) if (!all.has(t)) out.push(`src/legal.json: Tabelle ${t} gibt es nicht mehr.`);

  if (!callsTests(app)) out.push('tests/: legalTests aus kit/legal.mjs wird nirgends aufgerufen, was die App im Browser lädt und speichert, prüft also niemand.');
  return out;
}

/** Hugo-Seite: beide Seiten da und ausgefüllt, nichts Fremdes eingebettet. Die Links setzt das Theme in die Fußzeile. */
export function checkSiteLegal(site) {
  const out = [];
  const content = files(join(site, 'content'));
  const named = (name) => content.filter((p) => new RegExp(`(^|[\\\\/])${name}(\\.\\w+)?(\\.md|[\\\\/]index(\\.\\w+)?\\.md)$`).test(relative(site, p)));
  for (const name of ['impressum', 'datenschutz']) {
    const found = named(name);
    if (!found.length) out.push(`content/${name}.md fehlt.`);
    for (const p of found) if (!filled(readFileSync(p, 'utf8').replace(/^---[\s\S]*?\n---/, ''))) out.push(`${relative(site, p)}: leer oder noch mit Platzhalter.`);
  }
  for (const p of [...content, ...files(join(site, 'layouts')), ...files(join(site, 'assets')), ...files(join(site, 'static'))]) {
    const rel = relative(site, p).split(sep).join('/');
    if (rel.startsWith('static/kit/') || !/\.(md|html|css|js)$/.test(rel)) continue;
    readFileSync(p, 'utf8').split('\n').forEach((line, i) => {
      if (/kit-ok:\s*\S/.test(line)) return;
      const hit = /<(?:iframe|embed|video|audio|source)\b[^>]*\bsrc=["']https?:/i.test(line) || /\{\{[<%]\s*(youtube|vimeo|tweet|twitter|x|instagram|gist)\b/.test(line)
        || (/\.(css|js)$/.test(rel) && foreignHosts(rel.split('.').pop(), line).length > 0) || TRACKERS.some((t) => line.includes(t));
      if (hit) out.push(`${rel}:${i + 1}  Fremder Inhalt: Der Browser verrät dort die IP-Adresse. Verlinken statt einbetten, oder „kit-ok: Grund“ und in der Datenschutzerklärung nennen.`);
    });
  }
  return out;
}

/** Hinweis, wenn die Rechtslage im Kit lange niemand nachgelesen hat. Er lässt nichts scheitern. */
export function reviewHint(today = new Date(), { reviewed } = kitFacts()) {
  const days = Math.floor((today - new Date(reviewed)) / 86_400_000);
  return days > 365 ? `Hinweis: Die Rechtslage im Kit wurde zuletzt am ${reviewed} geprüft. docs/ARCHITEKTUR.md, Abschnitt „Recht“, im Kit neu prüfen.` : '';
}

/**
 * Für tests/e2e: legalTests(test, expect, { views: ['#/', '#/mehr'], guests: ['ext/regal/…'] }).
 * views sind Seiten mit Anmeldung, guests solche ohne. base ist der Ort von Impressum und Datenschutz. prepare(page) wie bei designTests.
 */
export function legalTests(test, expect, { views, guests = [], base = '/ext', prepare } = {}) {
  const facts = JSON.parse(readFileSync(join(HERE, '../src/legal.json'), 'utf8'));
  const storage = [...(facts.storage ?? []), ...kitFacts().storage];
  const allowed = (facts.services ?? []).filter((s) => s.from === 'browser').flatMap((s) => s.hosts);

  test('Recht: Impressum und Datenschutz sind erreichbar', async ({ page }) => {
    for (const [path, title] of [['impressum', 'Impressum'], ['datenschutz', 'Datenschutz']]) {
      const resp = await page.goto(`${base}/${path}`);
      expect(resp.status()).toBe(200);
      await expect(page.getByRole('heading', { level: 1, name: title })).toBeVisible();
    }
    for (const guest of guests) {
      for (const name of ['Impressum', 'Datenschutz']) {
        await page.goto(`/${guest}`);
        await page.getByRole('link', { name, exact: true }).click();
        await expect(page.getByRole('heading', { level: 1, name })).toBeVisible();
      }
    }
  });

  test('Recht: lädt und speichert nur, was in der Datenschutzerklärung steht', async ({ browser, baseURL }) => {
    const context = await browser.newContext({ baseURL });
    const origin = new URL(baseURL).origin;
    const loaded = new Set();
    context.on('request', (r) => { const url = new URL(r.url()); if (/^(https?|wss?):$/.test(url.protocol) && url.origin !== origin) loaded.add(url.hostname); });
    const page = await context.newPage();
    await prepare?.(page);
    for (const view of [...views, ...guests]) {
      await page.goto(`/${view}`);
      await page.waitForLoadState('networkidle');
    }
    const kept = await page.evaluate(async () => [
      ...Object.keys(localStorage), ...Object.keys(sessionStorage), ...await caches.keys(), ...(await indexedDB.databases()).map((d) => d.name),
    ]);
    const cookies = (await context.cookies()).map((c) => c.name);
    await context.close();
    const unknown = (names, entries) => names.filter((n) => !entries.some((s) => fits(n, s.key)));
    expect({
      'lädt von': [...loaded].filter((h) => !allowed.some((a) => within(h, a))),
      speichert: unknown(kept, storage),
      Cookies: unknown(cookies, storage.filter((s) => s.kind === 'cookie')),
    }, 'In src/legal.json fehlt etwas').toEqual({ 'lädt von': [], speichert: [], Cookies: [] });
  });
}
