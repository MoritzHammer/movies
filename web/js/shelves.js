// Regale teilen: auswählen, Vorschau, öffentlicher Link. Seite und Links kommen aus dem Kit, die Auswahl aus src/shares.rs.
import { api } from '/kit/js/api.js';
import { sharesView } from '/kit/js/shares.js';

export const shelvesView = sharesView({
  nouns: ['Titel', 'Titel'],
  tipHref: (tip) => `#/suche?q=${encodeURIComponent(tip.title)}`,
  groups: ({ signal }) => api.get('/api/shares/auswahl', { signal }),
});
