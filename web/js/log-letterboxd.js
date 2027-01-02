// „In Letterboxd eintragen“: auf iPhone und iPad gleich ins ausgefüllte Formular der App, sonst zur Filmseite.
// Beschrieben in https://github.com/Letterboxd/letterboxd-ios-x-callback-url. Die Notiz geht nicht mit,
// denn dort wäre sie öffentlich. Nur für Filme: Letterboxd führt zwar einige Miniserien,
// aber welche, lässt sich ohne Zugang zu Letterboxd nicht erkennen.
import { toast } from '/kit/js/ui.js';
import { isDay } from './film.js';

// Ein iPad meldet sich als Mac, hat aber einen Bildschirm zum Tippen.
const hasApp = () => /iPhone|iPad|iPod/.test(navigator.userAgent) || (/Macintosh/.test(navigator.userAgent) && navigator.maxTouchPoints > 1);

/** entry ist eine Sichtung. Der Tag bleibt genau der aus Movies, daran erkennt der Feed sie wieder. */
export function letterboxdUrl(film, entry) {
  // Ohne genauen Tag nur die Filmseite: Das Formular setzte sonst einen ein.
  if (!hasApp() || !isDay(entry.watched_on)) return `https://letterboxd.com/tmdb/${film.tmdb_id}/`;
  const again = film.viewings?.some((v) => v.watched_on < entry.watched_on) ?? film.seen;
  // Der Originaltitel, weil Letterboxd Filme nicht unter ihrem deutschen Namen führt.
  const values = { name: film.original_title, date: entry.watched_on, ...(entry.rating && { rating: entry.rating / 2 }), ...(again && { rewatch: true }) };
  // Nicht mit URLSearchParams: Das macht aus Leerzeichen ein Plus, die App läse es mit.
  return `letterboxd://x-callback-url/log?${Object.entries(values).map(([key, value]) => `${key}=${encodeURIComponent(value)}`).join('&')}`;
}

export function openLetterboxd(film, entry) {
  const url = letterboxdUrl(film, entry);
  if (url.startsWith('letterboxd:')) { location.href = url; return; }
  const tab = window.open(url, '_blank');
  if (tab) tab.opener = null;
  else toast('Der Browser hat das neue Fenster blockiert.', { actionLabel: 'Letterboxd öffnen', onAction: () => { window.open(url, '_blank', 'noopener'); } });
}
