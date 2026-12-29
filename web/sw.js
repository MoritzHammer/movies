// Version und Dateiliste setzt der Server ein. Hier steht nur, welche Daten offline lesbar sein sollen.
importScripts('/kit/js/sw-core.js');
kitServiceWorker({ version: '__KIT_VERSION__', shell: '__KIT_SHELL__', apiCache: ['/api/diary', '/api/watchlist', '/api/favorites', '/api/year-list', '/api/top-ten', '/api/tierlist', '/api/streaming', '/api/jellyfin/watchlist', '/api/upcoming', '/api/stats/top', '/api/discover'] });
