import { $ } from '/kit/js/dom.js';
import { startRouter } from '/kit/js/router.js';
import { initShell } from '/kit/js/shell.js';
import { collectionView } from './collection.js';
import { diaryView } from './diary.js';
import { importView } from './import.js';
import { moreView } from './more.js';
import { newsView } from './news.js';
import { openAddFilm, searchView } from './search.js';
import { statsView } from './stats.js';
import { titleView } from './title.js';

initShell();
const router = startRouter({
  appName: 'Movies',
  routes: [
    { path: '/', tab: 'sammlung', title: 'Sammlung', view: collectionView },
    { path: '/tagebuch', tab: 'tagebuch', title: 'Tagebuch', view: diaryView },
    // Alte Lesezeichen aus 0.1.0.
    { path: '/watchlist', tab: 'sammlung', title: 'Watchlist', view: () => location.replace('#/?status=watchlist') },
    { path: '/suche', tab: 'suche', title: 'Suche', view: searchView },
    { path: '/titel/:kind/:id', title: 'Titel', view: titleView },
    { path: '/neu', tab: 'sammlung', title: 'Neu für dich', view: newsView },
    { path: '/statistik', tab: 'mehr', title: 'Statistik', view: statsView },
    { path: '/import', tab: 'mehr', title: 'Import und Export', view: importView },
    { path: '/mehr', tab: 'mehr', title: 'Mehr', view: moreView },
  ],
});

/** Neu Eingetragenes sieht man in der Sammlung und im Tagebuch. Sonst bleibt die Seite und zeigt den neuen Stand. */
function onChanged(what) {
  if (what === 'saved' && !/^(#\/(tagebuch)?(\?.*)?)?$/.test(location.hash)) location.hash = '#/';
  else router.reload();
}

$('#btn-add').addEventListener('click', () => openAddFilm({ onChanged }));

// Lädt ein Plakat nicht, bleibt der Anfangsbuchstabe darunter stehen.
document.addEventListener('error', (e) => { if (e.target.matches?.('.poster img')) e.target.remove(); }, true);
