// Nachgebauter Letterboxd-Feed für Tests und zum Ausprobieren. Aufruf: node tests/e2e/fake-letterboxd.mjs 4193
// POST /entries setzt die Einträge von „moritz“ als [{ id, tmdb, day, stars }], POST /entries/anna die von „anna“. Andere gibt es nicht.
import { createServer } from 'node:http';

const entries = { moritz: [] };
const item = (e) => `<item> <guid isPermaLink="false">letterboxd-watch-${e.id}</guid> <letterboxd:watchedDate>${e.day}</letterboxd:watchedDate> ${e.stars ? `<letterboxd:memberRating>${e.stars}</letterboxd:memberRating>` : ''} <tmdb:movieId>${e.tmdb}</tmdb:movieId> </item>`;

createServer(async (req, res) => {
  const send = (status, body) => { res.writeHead(status, { 'Content-Type': 'application/rss+xml;charset=utf-8' }); res.end(body); };
  if (req.url === '/') return send(200, '');
  if (req.url.startsWith('/entries')) {
    const parts = [];
    for await (const part of req) parts.push(part);
    entries[req.url.split('/')[2] || 'moritz'] = JSON.parse(Buffer.concat(parts));
    return send(200, '');
  }
  const name = req.url.match(/^\/(\w+)\/rss\/$/)?.[1];
  if (!entries[name]) return send(404, '');
  return send(200, `<?xml version='1.0' encoding='utf-8'?>
<rss version="2.0" xmlns:letterboxd="https://letterboxd.com" xmlns:tmdb="https://themoviedb.org"><channel><title>Letterboxd - ${name[0].toUpperCase()}${name.slice(1)}</title>${entries[name].map(item).join('')}</channel></rss>`);
}).listen(Number(process.argv[2]), '127.0.0.1');
