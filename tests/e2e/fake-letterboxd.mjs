// Nachgebauter Letterboxd-Feed für Tests und zum Ausprobieren. Aufruf: node tests/e2e/fake-letterboxd.mjs 4193
// Es gibt nur „moritz“. POST /entries setzt die Einträge als [{ id, tmdb, day, stars }].
import { createServer } from 'node:http';

let entries = [];
const item = (e) => `<item> <guid isPermaLink="false">letterboxd-watch-${e.id}</guid> <letterboxd:watchedDate>${e.day}</letterboxd:watchedDate> ${e.stars ? `<letterboxd:memberRating>${e.stars}</letterboxd:memberRating>` : ''} <tmdb:movieId>${e.tmdb}</tmdb:movieId> </item>`;

createServer(async (req, res) => {
  const send = (status, body) => { res.writeHead(status, { 'Content-Type': 'application/rss+xml;charset=utf-8' }); res.end(body); };
  if (req.url === '/') return send(200, '');
  if (req.url === '/entries') {
    const parts = [];
    for await (const part of req) parts.push(part);
    entries = JSON.parse(Buffer.concat(parts));
    return send(200, '');
  }
  if (req.url !== '/moritz/rss/') return send(404, '');
  return send(200, `<?xml version='1.0' encoding='utf-8'?>
<rss version="2.0" xmlns:letterboxd="https://letterboxd.com" xmlns:tmdb="https://themoviedb.org"><channel><title>Letterboxd - moritz</title>${entries.map(item).join('')}</channel></rss>`);
}).listen(Number(process.argv[2]), '127.0.0.1');
