import { $ } from '/kit/js/dom.js';
import { startRouter } from '/kit/js/router.js';
import { initShell } from '/kit/js/shell.js';
import { diaryView } from './diary.js';
import { moreView } from './more.js';
import { openAddFilm, searchView } from './search.js';

initShell();
const router = startRouter({
  appName: 'Movies',
  routes: [
    { path: '/', tab: 'tagebuch', title: 'Tagebuch', view: diaryView },
    { path: '/suche', tab: 'suche', title: 'Suche', view: (ctx) => searchView({ ...ctx, onSaved: showDiary }) },
    { path: '/mehr', tab: 'mehr', title: 'Mehr', view: moreView },
  ],
});

/** Nach dem Eintragen immer ins Tagebuch, dort sieht man das Ergebnis. */
function showDiary() {
  if (['', '#/'].includes(location.hash)) router.reload();
  else location.hash = '#/';
}

$('#btn-add').addEventListener('click', () => openAddFilm({ onSaved: showDiary }));

// Lädt ein Plakat nicht, bleibt der Anfangsbuchstabe darunter stehen.
document.addEventListener('error', (e) => { if (e.target.matches?.('.poster img')) e.target.remove(); }, true);
