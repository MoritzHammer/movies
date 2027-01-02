// „Deine Ja und Nein“: was man beim Suchen mit anderen entschieden hat. Jedes lässt sich zurücknehmen.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { emptyState } from '/kit/js/shapes.js';
import { toast } from '/kit/js/ui.js';
import { filmLink, poster } from './film.js';

const FIRST = 30;

export async function decisionsView({ root, signal }) {
  let yes = true;
  let all = false;
  let list = await api.get('/api/decisions', { signal });
  const draw = () => {
    const found = list.filter((d) => d.yes === yes);
    const shown = all ? found : found.slice(0, FIRST);
    render(root, html`
      <div class="page-head"><h1 class="section-title" tabindex="-1">Ja und Nein</h1></div>
      <div class="stack narrow">
        <p class="body-copy">Das hast du beim Suchen mit anderen entschieden. Ein Ja kommt später eher wieder, ein Nein drei Monate lang nicht. Nur du siehst das.</p>
        ${list.length ? html`<div><div class="seg-group" role="group" aria-label="Auswahl"><button type="button" data-yes="1" aria-pressed="${yes}">Ja</button><button type="button" data-yes="" aria-pressed="${!yes}">Nein</button></div></div>` : ''}
        ${shown.length ? html`<ul class="list">${shown.map((d, i) => html`<li class="list-row"><a class="grow film-link" href="${filmLink(d)}">${poster(d)}<span class="grow list-row-title">${d.title}</span></a>
          <button type="button" class="icon-btn" data-forget="${i}" aria-label="„${d.title}“ vergessen" title="Vergessen"><span aria-hidden="true">✕</span></button></li>`)}</ul>`
          : emptyState({ title: list.length ? `Kein ${yes ? 'Ja' : 'Nein'}` : 'Noch nichts entschieden', text: 'Hier steht es, sobald du in einer Gruppe oder mit einem Gast gesucht hast.', action: html`<a class="btn" href="#/gruppen">Gruppen</a>` })}
        ${shown.length < found.length ? html`<div><button type="button" class="btn" data-all>Alle ${found.length} anzeigen</button></div>` : ''}
      </div>`);
    for (const btn of root.querySelectorAll('[data-yes]')) btn.addEventListener('click', () => { yes = Boolean(btn.dataset.yes); all = false; draw(); $(`[data-yes="${yes ? 1 : ''}"]`, root).focus(); });
    $('[data-all]', root)?.addEventListener('click', () => { all = true; draw(); root.querySelectorAll('.film-link')[FIRST].focus(); });
    for (const btn of root.querySelectorAll('[data-forget]')) {
      btn.addEventListener('click', async () => {
        const gone = shown[btn.dataset.forget];
        const url = `/api/decisions/${gone.kind}/${gone.tmdb_id}`;
        btn.disabled = true;
        try {
          await api.del(url);
        } catch (err) {
          btn.disabled = false;
          toast(err.message, { kind: 'error' });
          return;
        }
        const before = list;
        list = list.filter((d) => d !== gone);
        draw();
        $('h1', root).focus({ preventScroll: true });
        toast(`„${gone.title}“ ist vergessen.`, { actionLabel: 'Rückgängig', onAction: async () => {
          try { await api.put(url, { yes: gone.yes }); } catch (err) { toast(err.message, { kind: 'error' }); return; }
          list = before;
          if (!signal.aborted) draw();
        } });
      });
    }
  };
  draw();
}
