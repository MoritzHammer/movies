import { getMe, mountUserPill } from '/kit/js/account.js';
import { initBackground } from '/kit/js/backgrounds.js';
import { $ } from '/kit/js/dom.js';
import { startRouter } from '/kit/js/router.js';
import { initShell } from '/kit/js/shell.js';
import { initBack, originTab } from './back.js';
import { collectionView } from './collection.js';
import { diaryView } from './diary.js';
import { discoverView } from './discover.js';
import { moreView } from './more.js';
import { newsView } from './news.js';
import { personView } from './person.js';
import { replaceBroken } from './film.js';
import { initQuickMenu } from './quick.js';
import { initHeaderSearch, openAddFilm, searchView } from './search.js';
import { settings } from './settings.js';
import { statsView } from './stats.js';
import { titleView } from './title.js';
import { tonightView } from './tonight.js';

initShell();
initBackground();
initBack();
initHeaderSearch();
mountUserPill();
const router = startRouter({
  // Ohne title an den Seiten steht im Browser-Tab immer nur „Movies“, so will es Moritz.
  appName: 'Movies',
  // Was man selten öffnet, lädt erst dann. Das hält den ersten Start kurz (Startzeit-Test).
  routes: [
    { path: '/', tab: 'sammlung', view: collectionView },
    { path: '/tagebuch', tab: 'tagebuch', view: diaryView },
    // Alte Lesezeichen aus 0.1.0.
    { path: '/watchlist', tab: 'sammlung', view: () => location.replace('#/?status=watchlist') },
    { path: '/suche', tab: 'suche', view: searchView },
    { path: '/entdecken', tab: 'entdecken', view: discoverView },
    { path: '/heute', tab: 'entdecken', view: tonightView },
    { path: '/titel/:kind/:id', tab: originTab, view: titleView },
    { path: '/person/:id', tab: originTab, view: personView },
    { path: '/freunde', tab: 'freunde', view: async (ctx) => (await import('./friends.js')).friendsView(ctx) },
    { path: '/freund/:id', tab: 'freunde', view: async (ctx) => (await import('./friends.js')).friendView(ctx) },
    { path: '/gruppen', tab: 'freunde', view: async (ctx) => (await import('./groups.js')).groupsView(ctx) },
    { path: '/gruppe/:id', tab: 'freunde', view: async (ctx) => (await import('./groups.js')).groupView(ctx) },
    { path: '/finden/:id', tab: originTab, view: async (ctx) => (await import('./round.js')).roundView(ctx) },
    { path: '/entscheidungen', tab: 'freunde', view: async (ctx) => (await import('./decisions.js')).decisionsView(ctx) },
    { path: '/neu', tab: 'mehr', view: newsView },
    { path: '/jahr', tab: 'mehr', view: async (ctx) => (await import('./year-list.js')).yearListView(ctx) },
    { path: '/teilen', tab: 'mehr', view: async (ctx) => (await import('./shelves.js')).shelvesView(ctx) },
    { path: '/starts', tab: 'mehr', view: async (ctx) => (await import('./upcoming.js')).upcomingView(ctx) },
    { path: '/statistik', tab: 'statistik', view: statsView },
    { path: '/rueckblick', tab: 'statistik', view: async (ctx) => (await import('./review.js')).reviewView(ctx) },
    { path: '/tierlist', tab: 'statistik', view: async (ctx) => (await import('./tierlist.js')).tierlistView(ctx) },
    { path: '/top', tab: 'statistik', view: async (ctx) => (await import('./top-ten.js')).topTenView(ctx) },
    { path: '/bewertungen', tab: 'statistik', view: async (ctx) => (await import('./rated.js')).ratedView(ctx) },
    { path: '/aufraeumen', tab: 'settings', view: async (ctx) => (await import('./tidy.js')).tidyView(ctx) },
    { path: '/nachtragen', tab: 'settings', view: async (ctx) => (await import('./catchup.js')).catchupView(ctx) },
    // Alte Lesezeichen aus 0.4.0 und 0.5.0.
    { path: '/nachholen', tab: 'mehr', view: () => location.replace('#/aufraeumen') },
    // Bis 0.11.0 eigene Seiten unter „Mehr“, seitdem in den Einstellungen.
    { path: '/dienste', view: () => location.replace('#/settings/dienste') },
    { path: '/darstellung', view: () => location.replace('#/settings/darstellung') },
    { path: '/import', view: () => location.replace('#/settings/werkzeuge?sec=sec-import') },
    { path: '/mehr', tab: 'mehr', view: moreView },
    ...settings,
  ],
});

/** Neu Eingetragenes sieht man in der Sammlung und im Tagebuch. Sonst bleibt die Seite und zeigt den neuen Stand. */
function onChanged(what) {
  if (what === 'saved' && !/^(#\/(tagebuch)?(\?.*)?)?$/.test(location.hash)) location.hash = '#/';
  else router.reload();
}

/** Beim allerersten Öffnen wird nach den Diensten gefragt. Danach lädt die Datei dafür nicht mehr mit. */
async function welcome() {
  const me = await getMe().catch(() => null);
  if (me?.setup === 'offen' && await (await import('./welcome.js')).askServices()) router.reload();
}
welcome();

initQuickMenu(() => router.reload());
$('#btn-add').addEventListener('click', () => openAddFilm({ onChanged }));

document.addEventListener('error', (e) => { if (e.target.matches?.('.poster img')) replaceBroken(e.target); }, true);
