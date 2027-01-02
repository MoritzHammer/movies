// „Zusammen geschaut“: beim Eintragen auswählen, wer dabei war, und beim anderen das Angebot, es zu übernehmen.
import { api } from '/kit/js/api.js';
import { html, render } from '/kit/js/dom.js';
import { toast } from '/kit/js/ui.js';
import { dayText, filmLink, isDay, isOwn, openViewing, poster } from './film.js';
import { positionText, savePosition } from './position.js';

/** Eine Sichtung, kein Stand. Ohne Datum nachgetragen ist watched_on leer, aber da. */
const isSeen = (o) => o.watched_on !== null;

/** Auswahl, wer dabei war. Ohne Freunde und Gruppen bleibt der Platz leer. read() gibt die Gewählten zurück, oder nichts, wenn es keine Auswahl gab. */
export function mountCompanions(el, film) {
  let people = [];
  if (!isOwn(film)) {
    api.get(`/api/together/people?kind=${film.kind}&tmdb_id=${film.tmdb_id}`).then((found) => {
      if (!found.length || !el.isConnected) return;
      people = found;
      render(el, html`<fieldset class="field"><legend>Zusammen geschaut mit</legend>
        <div class="together-people">${people.map((p) => html`<label class="group-pick"><input type="checkbox" value="${p.id}" ${p.usual ? 'checked' : ''}>${p.name}</label>`)}</div>
        <p class="hint">Wer dabei war, kann es mit einem Tipp übernehmen. Deine Sterne und deine Notiz gehen nicht mit.</p></fieldset>`);
    }).catch(() => {}); // Eintragen geht auch ohne.
  }
  return () => (people.length ? people.filter((p) => el.querySelector(`input[value="${p.id}"]`).checked) : undefined);
}

/** Wer dabei war, als Angabe für den Server. */
export const withIds = (people) => (people ? { with: people.map((p) => p.id) } : {});

/** Ergänzt eine Meldung um die Namen. */
export const offeredTo = (people) => (people?.length ? ` ${people.map((p) => p.name).join(', ')} ${people.length === 1 ? 'kann' : 'können'} es übernehmen.` : '');

const standOf = (o) => ({ season: o.season, episode: o.episode, minute: o.minute });
const offered = (o) => positionText({ kind: o.kind, runtime: o.runtime, at_season: o.season, at_episode: o.episode, at_minute: o.minute });
const mine = (o) => positionText({ kind: o.kind, runtime: o.runtime, at_season: o.my_season, at_episode: o.my_episode, at_minute: o.my_minute });

/** „Staffel 5, Folge 14“ oder „Staffel 5 gesehen am 2. Januar 2027“ */
export const offerText = (o) => (isSeen(o) ? `${o.season ? `Staffel ${o.season} gesehen` : o.kind === 'serie' ? 'Ganze Serie gesehen' : 'Gesehen'}${isDay(o.watched_on) ? ` am ${dayText(o.watched_on)}` : o.watched_on ? ` ${dayText(o.watched_on).replace('Vor', 'vor')}` : ''}` : offered(o));

export const takeLabel = (o) => (isSeen(o) ? 'Eintragen' : 'Übernehmen');

/** Zeile eines Angebots. Auf der Seite des Titels (alone) ohne Plakat und Namen. Die Knöpfe verbindet bindOffers. */
export const offerRow = (o, i, alone = false) => {
  const text = html`<span class="grow film-main"><span class="list-row-title">${alone ? `Mit ${o.friend} geschaut?` : o.title}</span>
    <span class="meta-label">${alone ? '' : `Mit ${o.friend}: `}${offerText(o)}</span>
    ${mine(o) && !isSeen(o) ? html`<span class="meta-label">Dein Stand: ${mine(o)}</span>` : ''}</span>`;
  return html`<li class="list-row together-row">${alone ? text : html`<a class="grow film-link" href="${filmLink(o)}">${poster(o)}${text}</a>`}
    <span class="row"><button type="button" class="btn" data-take="${i}" aria-label="„${o.title}“ mit ${o.friend} ${takeLabel(o).toLowerCase()}">${takeLabel(o)}</button><button type="button" class="btn btn--quiet" data-refuse="${i}" aria-label="„${o.title}“ mit ${o.friend} ablehnen">Ablehnen</button></span></li>`;
};

const restore = (o) => api.post(`/api/together/${o.id}/restore`);

/** Stellt den eigenen Stand von vorher wieder her und bietet den anderen noch einmal an. */
async function undoTake(o) {
  const { kind, tmdb_id } = o;
  if (mine(o)) await savePosition(o, { season: o.my_season, episode: o.my_episode, minute: o.my_minute });
  else {
    await api.del('/api/watchlist/position', { body: { kind, tmdb_id } });
    if (!o.my_watchlist_id) await api.del(`/api/watchlist/${(await api.get(`/api/titles/${kind}/${tmdb_id}`)).watchlist_id}`);
    else if (!o.my_started) await api.post('/api/watchlist', { kind, tmdb_id, started: false });
  }
  await restore(o);
}

/** onChanged() kommt nach jeder Änderung, auch nach „Rückgängig“. */
export function bindOffers(root, offers, onChanged) {
  const run = async (btn, work) => {
    btn.disabled = true;
    try {
      await work();
    } catch (err) {
      toast(err.message, { kind: 'error' });
    }
    await onChanged();
  };
  const undo = (work) => ({ actionLabel: 'Rückgängig', onAction: async () => { await work(); await onChanged(); } });
  for (const btn of root.querySelectorAll('[data-take]')) {
    const o = offers[btn.dataset.take];
    btn.addEventListener('click', () => {
      // Gesehenes geht durch das gewohnte Fenster, damit man gleich eigene Sterne geben kann.
      if (isSeen(o)) openViewing({ film: { ...o, id: null }, onChanged });
      else run(btn, async () => { await savePosition(o, standOf(o)); toast(`„${o.title}“: ${offerText(o)} übernommen.`, { kind: 'ok', ...undo(() => undoTake(o)) }); });
    });
  }
  for (const btn of root.querySelectorAll('[data-refuse]')) {
    const o = offers[btn.dataset.refuse];
    btn.addEventListener('click', () => run(btn, async () => { await api.post(`/api/together/${o.id}/dismiss`); toast('Abgelehnt.', undo(() => restore(o))); }));
  }
}
