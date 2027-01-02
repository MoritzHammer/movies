// „Finde Film“ und „Finde Serie“ in der App. Die Ansicht selbst steht in round-ui.js, weil der Gast sie auch bekommt.
import { api } from '/kit/js/api.js';
import { html, render } from '/kit/js/dom.js';
import { emptyState } from '/kit/js/shapes.js';
import { confirmDialog } from '/kit/js/ui.js';
import { filmLink } from './film.js';
import { mountRound } from './round-ui.js';

/** Teilen-Menü des Geräts, sonst Zwischenablage. Erst beim Antippen geladen, weil die Datei groß ist. */
const sendLink = async (path) => (await import('/kit/js/shares.js')).sendLink(path, 'Welchen Film schauen wir?');

export async function roundView({ root, params, signal, onLeave }) {
  const url = `/api/rounds/${params.id}`;
  const over = (state) => {
    if (state.next) { location.replace(`#/finden/${state.next}`); return; }
    render(root, html`<h1 class="section-title" tabindex="-1">Was schauen wir?</h1>${emptyState({
      title: 'Diese Suche ist vorbei', text: 'Fang einfach eine neue an.',
      action: html`<a class="btn" href="${state.group_id ? `#/gruppe/${state.group_id}` : '#/entdecken'}">${state.group_id ? 'Zur Gruppe' : 'Entdecken'}</a>` })}`);
  };
  await mountRound(root, {
    signal, onLeave, over, sendLink,
    canLog: true,
    href: filmLink,
    services: '#/settings/dienste',
    client: {
      get: () => api.get(url, { signal }),
      genres: (body) => api.put(`${url}/genres`, body),
      draw: () => api.post(`${url}/draw`),
      vote: (body) => api.put(`${url}/vote`, body),
      stop: (stopped) => api.put(`${url}/stop`, { stopped }),
    },
    async again(state) {
      const busy = state.people.some((p) => !p.me && p.picked && !p.done);
      if (busy && !await confirmDialog({ title: 'Neue Suche?', message: 'Es sind noch nicht alle fertig. Ihre Auswahl für diese Suche ist dann weg.', confirmLabel: 'Neue Suche' })) return;
      const where = state.group ? { group_id: state.group.id } : { guest: !state.alone };
      const { id } = await api.post('/api/rounds', { ...where, kind: state.kind, replaces: state.id });
      location.replace(`#/finden/${id}`);
    },
    async end(state) {
      if (!await confirmDialog({ title: 'Suche beenden?', message: 'Der Link für deinen Gast gilt dann nicht mehr.', confirmLabel: 'Beenden' })) return;
      await api.del(`/api/rounds/${state.id}`);
      location.hash = '#/gruppen';
    },
  });
}
