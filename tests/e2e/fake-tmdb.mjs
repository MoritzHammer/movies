// Nachgebautes TMDB für Tests und zum Ausprobieren. Aufruf: node tests/e2e/fake-tmdb.mjs 4191
// Suche nach „ausfall“ liefert einen Fehler.
import { createServer } from 'node:http';

const film = (id, title, original_title, release_date, poster_path = `/${id}.jpg`) => ({ kind: 'movie', id, title, original_title, release_date, poster_path, vote_average: 7.94, vote_count: poster_path ? 1200 : 0 });
const show = (id, name, first_air_date, number_of_seasons) => ({ kind: 'tv', id, name, original_name: name, first_air_date, poster_path: `/${id}.jpg`, vote_average: 8.9, vote_count: 900, number_of_seasons });
const TRICKY = '<img src=x onerror=alert(1)> Donaudampfschifffahrtselektrizitätenhauptbetriebswerkbauunterbeamtengesellschaft';
const FILMS = [
  film(949, 'Heat', 'Heat', '1995-12-15'),
  film(603, 'Matrix', 'The Matrix', '1999-03-31'),
  film(348, 'Alien – Das unheimliche Wesen aus einer fremden Welt', 'Alien', '1979-05-25'),
  film(78, 'Blade Runner', 'Blade Runner', '1982-06-25'),
  film(335984, 'Blade Runner 2049', 'Blade Runner 2049', '2017-10-04'),
  film(582, 'Das Leben der Anderen', 'Das Leben der Anderen', '2006-03-23'),
  film(832, 'M – Eine Stadt sucht einen Mörder', 'M – Eine Stadt sucht einen Mörder', '1931-05-11'),
  film(19, 'Metropolis', 'Metropolis', '1927-02-06'),
  film(129, 'Chihiros Reise ins Zauberland', '千と千尋の神隠し', '2001-07-20'),
  film(976893, 'Perfect Days', 'Perfect Days', '2023-12-21'),
  film(1, TRICKY, TRICKY, '', null),
  show(1396, 'Breaking Bad', '2008-01-20', 5),
  film(701, 'Zwilling', 'Zwilling', '2017-06-01'),
  show(702, 'Zwilling', '2017-12-01', 1),
  show(70523, 'Dark', '2017-12-01', 3),
  film(990, 'Morgenland', 'Tomorrowland', '2099-02-01'),
  show(991, 'Übermorgen', '2020-01-01', 2),
  ...Array.from({ length: 25 }, (_, i) => film(1000 + i, `Serienfilm ${i + 1}`, `Serienfilm ${i + 1}`, `${1990 + i}-01-01`)),
];
const IMDB = { 949: 'tt0113277', 603: 'tt0133093', 78: 'tt0083658', 1396: 'tt0903747' };
const RUNTIME = { 949: { runtime: 170 }, 78: { runtime: 117 }, 335984: { runtime: 164 }, 603: { runtime: 136 }, 1396: { episode_run_time: [], last_episode_to_air: { runtime: 47 } } };
const SERVICES = { Netflix: 8, 'Amazon Prime Video': 9, WOW: 30, 'Disney Plus': 337, 'RTL+': 298, 'Joyn Plus': 421, 'ARD Mediathek': 219, ZDF: 537, Arte: 234, 'Paramount Plus': 531, 'Apple TV Plus': 350, MUBI: 11, 'Crunchyroll': 283, 'Netflix Standard with Ads': 1796, MagentaTV: 178, 'Apple TV': 2, 'Amazon Video': 10, 'Pluto TV': 300, Netzkino: 28 };
const offer = (provider_name) => ({ provider_id: SERVICES[provider_name], provider_name, logo_path: `/${provider_name.toLowerCase().replaceAll(' ', '')}.jpg` });
const OFFERS = { link: 'https://www.themoviedb.org/movie/949/watch?locale=DE', flatrate: ['Netflix', 'Amazon Prime Video', 'WOW'].map(offer), free: ['ARD Mediathek'].map(offer), ads: ['RTL+'].map(offer), rent: ['Apple TV', 'Amazon Video', 'MagentaTV'].map(offer), buy: ['Apple TV', 'Amazon Video'].map(offer) };
// Breaking Bad hat fünf alte Staffeln. Bei Dark ist die dritte erst 2026 erschienen, mit zwei Folgen je Staffel.
const DAYS = { 1396: ['2008-01-20', '2009-03-08', '2010-03-21', '2011-07-17', '2012-07-15'], 70523: ['2017-12-01', '2019-06-21', '2026-02-01'], 991: ['2020-01-01', '2100-01-05'] };
const german = (day, type) => ({ release_date: `${day}T00:00:00.000Z`, type });
const RELEASES = { 990: { release_dates: { results: [{ iso_3166_1: 'DE', release_dates: [german('2099-06-04', 4), german('2099-03-12', 3)] }] } } };
const seasons = (id) => (DAYS[id] ? { seasons: DAYS[id].map((air_date, i) => ({ season_number: i + 1, air_date, episode_count: 2 })), next_episode_to_air: null } : {});
const about = (id, overview, genres) => ({ [id]: { backdrop_path: `/${id}-szene.jpg`, overview, genres: genres.map((name) => ({ name })), videos: { results: [{ key: `trailer-${id}`, site: 'YouTube', type: 'Trailer', iso_639_1: 'de', official: true }] } } });
const ABOUT = {
  ...about(949, 'Ein Kommissar jagt in Los Angeles einen Dieb, der ihm ähnlicher ist, als beiden lieb ist.', ['Krimi', 'Drama']),
  ...about(1396, 'Ein Chemielehrer erfährt, dass er schwer krank ist, und steigt mit einem früheren Schüler ins Drogengeschäft ein.', ['Drama', 'Krimi']),
};
// Michael Mann führt auch bei Blade Runner Regie, damit jemand zweimal vorkommt.
const actor = (id, name, character, order) => ({ id, name, character, order, profile_path: `/p${id}.jpg` });
const MANN = { id: 638, name: 'Michael Mann', job: 'Director', profile_path: null };
const CAST = [actor(1158, 'Al Pacino', 'Vincent Hanna', 0), actor(380, 'Robert De Niro', 'Neil McCauley', 1), ...Array.from({ length: 12 }, (_, i) => actor(2000 + i, `Nebenrolle ${i + 1}`, '', i + 2))];
const CREDITS = {
  949: { credits: { cast: CAST, crew: [MANN] }, origin_country: ['US'] },
  78: { credits: { cast: CAST.slice(0, 1), crew: [MANN] }, origin_country: ['US', 'HK'], genres: [{ name: 'Krimi' }] },
  1396: { aggregate_credits: { cast: [{ id: 17419, name: 'Bryan Cranston', order: 0, roles: [{ character: 'Walter White' }] }], crew: [] }, created_by: [{ id: 66633, name: 'Vince Gilligan' }], origin_country: ['US'] },
};
const SAGA = { 78: 8, 335984: 8 };
const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAIAAAADCAIAAAA2iEnWAAAAEElEQVR4nGMQ8d0MRAwoFABARwZ5jbb2EQAAAABJRU5ErkJggg==', 'base64');
const PER_PAGE = 20;

createServer((req, res) => {
  const { pathname, searchParams } = new URL(req.url, 'http://localhost');
  const send = (status, body) => { res.writeHead(status, { 'Content-Type': 'application/json' }); res.end(JSON.stringify(body)); };
  // Ein blaues Plakat für „Teilen“.
  if (pathname.startsWith('/t/p/')) {
    res.writeHead(200, { 'Content-Type': 'image/png' });
    return res.end(PNG);
  }
  if (pathname === '/') return send(200, {});
  if (searchParams.get('api_key') !== 'test') return send(401, { status_code: 7, success: false });
  if (pathname === '/search/movie' || pathname === '/search/tv') {
    const kind = pathname.slice('/search/'.length);
    const q = searchParams.get('query').toLowerCase();
    if (q === 'ausfall') return send(503, { status_code: 9, success: false });
    const page = Number(searchParams.get('page') ?? 1);
    const year = searchParams.get('year') ?? searchParams.get('first_air_date_year') ?? '';
    // Der Import fragt auf Englisch, da zählt nur der Originaltitel.
    const german = searchParams.get('language') === 'de-DE';
    const name = (f) => `${german ? f.title ?? f.name : ''} ${f.original_title ?? f.original_name}`.toLowerCase();
    const all = FILMS.filter((f) => f.kind === kind && name(f).includes(q) && (!german || (f.release_date ?? f.first_air_date).startsWith(year))).map(({ kind: _, number_of_seasons, ...f }) => f);
    return send(200, { page, results: all.slice((page - 1) * PER_PAGE, page * PER_PAGE), total_pages: Math.ceil(all.length / PER_PAGE), total_results: all.length });
  }
  if (pathname.startsWith('/find/')) {
    const hit = FILMS.find((f) => pathname === `/find/${IMDB[f.id]}`);
    return send(200, { movie_results: hit?.kind === 'movie' ? [hit] : [], tv_results: hit?.kind === 'tv' ? [hit] : [] });
  }
  // „Heat“, „Serienfilm“ und Serien laufen irgendwo, alles andere nirgends. „Metropolis“ meldet einen Fehler.
  if (pathname.endsWith('/watch/providers')) {
    if (pathname === '/movie/19/watch/providers') return send(503, { status_code: 9, success: false });
    return send(200, { results: pathname.startsWith('/tv/') || pathname.startsWith('/movie/949/') || /^\/movie\/10\d\d\//.test(pathname) ? { DE: OFFERS } : pathname.startsWith('/movie/78/') ? { DE: { ...OFFERS, free: [], ads: [] } } : {} });
  }
  if (pathname.startsWith('/watch/providers/')) return send(200, { results: Object.keys(SERVICES).map((name, i) => ({ ...offer(name), display_priority: 0, display_priorities: { DE: i } })) });
  // Al Pacino spielt auch in allen Serienfilmen, Michael Mann führt nur bei zwei Filmen Regie. Bei Bryan Cranston fällt TMDB aus.
  if (pathname === '/person/17419/movie_credits') return send(503, { status_code: 9, success: false });
  if (pathname.endsWith('/movie_credits')) {
    const films = FILMS.filter((f) => f.id === 949 || f.id === 78 || (pathname === '/person/1158/movie_credits' && (f.id >= 1000 && f.id < 1025 || f.id === 1)));
    return send(200, pathname === '/person/638/movie_credits' ? { cast: [], crew: films.map((f) => ({ ...f, job: 'Director' })) } : { cast: films, crew: [] });
  }
  // „Finde Film“ und „Finde Serie“, erkennbar an den Genres, die nicht kommen sollen. Horror findet nichts.
  if (pathname.startsWith('/discover/') && searchParams.get('without_genres')?.split(',').includes('10763')) {
    const wanted = searchParams.get('with_genres')?.split('|').map(Number);
    const results = FILMS.filter((f) => pathname.endsWith(f.kind) && ![1, 19, 990].includes(f.id)).map((f) => ({ ...f, genre_ids: f.id === 949 ? [80, 18] : f.id % 2 ? [35] : [28, 10759, 18] }))
      .filter((f) => !wanted || f.genre_ids.some((id) => wanted.includes(id)));
    return send(200, { page: 1, results, total_pages: 1 });
  }
  // Zum Entdecken: Bestbewertete ohne den Film ohne Plakat, je Genre nur „Blade Runner 2049“. Den importiert kein anderer Test: Was hier vorgemerkt und gelöscht wird, käme dort nicht zurück.
  if (pathname === '/movie/top_rated' || pathname === '/discover/movie') {
    const page = Number(searchParams.get('page') ?? 1);
    const all = FILMS.filter((f) => f.kind === 'movie' && f.id !== 1 && (!searchParams.has('with_genres') || f.id === 335984))
      .filter((f) => f.release_date >= (searchParams.get('primary_release_date.gte') ?? '') && f.release_date <= (searchParams.get('primary_release_date.lte') ?? '9'));
    return send(200, { page, results: all.slice((page - 1) * PER_PAGE, page * PER_PAGE), total_pages: Math.ceil(all.length / PER_PAGE) });
  }
  // Von „Blade Runner“ gibt es einen zweiten Teil.
  if (pathname === '/collection/8') return send(200, { id: 8, name: 'Blade Runner Filmreihe', parts: FILMS.filter((f) => SAGA[f.id] === 8) });
  const person = [MANN, ...CAST, ...CREDITS[1396].aggregate_credits.cast].find((p) => pathname === `/person/${p.id}`);
  if (person) return send(200, person);
  const images = FILMS.find((f) => pathname === `/${f.kind}/${f.id}/images`);
  if (images) return send(200, { posters: images.poster_path ? ['', '-2', '-3'].map((n) => ({ file_path: `/${images.id}${n}.jpg` })) : [] });
  const found = FILMS.find((f) => pathname === `/${f.kind}/${f.id}`);
  return found ? send(200, { ...found, ...ABOUT[found.id], ...CREDITS[found.id], ...RUNTIME[found.id], ...seasons(found.id), ...RELEASES[found.id], belongs_to_collection: SAGA[found.id] ? { id: SAGA[found.id] } : null, external_ids: { imdb_id: IMDB[found.id] ?? null } }) : send(404, { status_code: 34, success: false });
}).listen(Number(process.argv[2]), '127.0.0.1');
