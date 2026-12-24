// Nachgebautes OMDb für Tests und zum Ausprobieren. Aufruf: node tests/e2e/fake-omdb.mjs 4194
// Wie beim Vorbild fehlt Serien meist der Wert von Rotten Tomatoes. Alles außer den Titeln unten ist dort unbekannt.
import { createServer } from 'node:http';

const TITLES = {
  tt0113277: { imdbRating: '8.3', Ratings: [{ Source: 'Internet Movie Database', Value: '8.3/10' }, { Source: 'Rotten Tomatoes', Value: '84%' }, { Source: 'Metacritic', Value: '76/100' }] },
  tt0903747: { imdbRating: '9.5', Ratings: [{ Source: 'Internet Movie Database', Value: '9.5/10' }] },
};

createServer((req, res) => {
  const { searchParams } = new URL(req.url, 'http://localhost');
  const send = (status, body) => { res.writeHead(status, { 'Content-Type': 'application/json' }); res.end(JSON.stringify(body)); };
  if (!searchParams.has('i')) return send(200, {});
  if (searchParams.get('apikey') !== 'test') return send(401, { Response: 'False', Error: 'Invalid API key!' });
  const found = TITLES[searchParams.get('i')];
  return send(200, found ? { ...found, Response: 'True' } : { Response: 'False', Error: 'Error getting data.' });
}).listen(Number(process.argv[2]), '127.0.0.1');
