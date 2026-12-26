// Nachgebautes Jellyfin für Tests und zum Ausprobieren. Aufruf: node tests/e2e/fake-jellyfin.mjs 4192
// Anmelden geht als „Local“ mit dem Passwort „geheim“. Dort gibt es Heat, Matrix und Breaking Bad.
// Anfangs ist nichts gesehen. POST /watched setzt { films: [...], episodes: [...] }.
import { createServer } from 'node:http';

let watched = { films: [], episodes: [] };
const played = (day) => ({ Played: true, PlayCount: 1, LastPlayedDate: `${day}T12:00:00.0000000Z` });

createServer(async (req, res) => {
  const { pathname, searchParams } = new URL(req.url, 'http://localhost');
  const send = (status, body) => { res.writeHead(status, { 'Content-Type': 'application/json' }); res.end(JSON.stringify(body)); };
  if (pathname === '/') return send(200, {});
  const parts = [];
  for await (const part of req) parts.push(part);
  const body = parts.length ? JSON.parse(Buffer.concat(parts)) : {};
  if (pathname === '/watched') {
    watched = { films: [], episodes: [], ...body };
    return send(200, {});
  }
  if (pathname === '/Users/AuthenticateByName') {
    if (body.Username !== 'Local' || body.Pw !== 'geheim') return send(401, {});
    return send(200, { User: { Id: 'u1', Name: 'Local' }, AccessToken: 'test' });
  }
  if (!req.headers.authorization?.includes('Token="test"')) return send(401, {});
  if (pathname === '/Sessions/Logout') return send(204, {});
  const all = !searchParams.has('isPlayed') && searchParams.get('enableUserData') === 'false';
  const stock = (ids) => ids.map((id) => ({ Id: `${id}`, ProviderIds: { Tmdb: `${id}` } }));
  const items = {
    Movie: () => all ? stock([949, 603]) : watched.films.map((f) => ({ Id: `m${f.tmdb}`, Name: '', ProviderIds: { Tmdb: `${f.tmdb}` }, UserData: played(f.day) })),
    Episode: () => watched.episodes.map((e) => ({ Id: `e${e.season}-${e.number}`, SeriesId: `s${e.show}`, ParentIndexNumber: e.season, IndexNumber: e.number, UserData: played(e.day) })),
    Series: () => all ? stock([1396]) : [...new Set(watched.episodes.map((e) => e.show))].map((id) => ({ Id: `s${id}`, ProviderIds: { Tmdb: `${id}` } })),
  }[searchParams.get('includeItemTypes')];
  return pathname === '/Items' && items ? send(200, { Items: items(), TotalRecordCount: 0, StartIndex: 0 }) : send(404, {});
}).listen(Number(process.argv[2]), '127.0.0.1');
