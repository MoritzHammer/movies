// Nachgebauter IPTV-Anbieter (Xtream) für Tests und zum Ausprobieren. Aufruf: node tests/e2e/fake-xtream.mjs 4196 [Anzahl]
// Mit Anzahl kommen so viele erfundene Filme dazu, um große Listen zu prüfen.
import { createServer } from 'node:http';

const EXTRA = Number(process.argv[3] || 0);
const FILMS = [
  { name: 'DE - Heat (1995) 4K', stream_id: 1, stream_type: 'movie', category_id: '10' },
  { name: '|DE| Blade Runner 2049', stream_id: 2, year: '2017', tmdb: '335984' },
];
const SHOWS = [{ name: 'Dark [DE]', series_id: 1, releaseDate: '2020-06-27', release_date: '2020-06-27' }];

createServer((req, res) => {
  const { pathname, searchParams } = new URL(req.url, 'http://localhost');
  const send = (status, body) => { res.writeHead(status, { 'Content-Type': 'application/json' }); res.end(JSON.stringify(body)); };
  if (pathname !== '/player_api.php') return send(200, {});
  if (searchParams.get('username') !== 'moritz' || searchParams.get('password') !== 'geheim') return send(200, { user_info: { auth: 0 } });
  if (searchParams.get('action') === 'get_series') return send(200, SHOWS);
  const extra = Array.from({ length: EXTRA }, (_, i) => ({ num: i, name: `DE - Erfundener Film ${i} (${1950 + (i % 75)}) 4K`, stream_type: 'movie', stream_id: i + 10, stream_icon: `https://bilder.example/${'x'.repeat(80)}/${i}.jpg`, rating: '6.5', rating_5based: 3.2, added: '1700000000', category_id: '10', category_ids: [10], container_extension: 'mkv', custom_sid: null, direct_source: '' }));
  return send(200, [...FILMS, ...extra]);
}).listen(Number(process.argv[2]), '127.0.0.1');
