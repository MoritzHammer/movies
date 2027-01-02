// Freunde: sehen gegenseitig, was sie gesehen haben, mit Tag und Sternen, nach dem Vorbild des Lesekreises der Bibliothek. Erst nach der Zusage.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { emptyState } from '/kit/js/shapes.js';
import { starsText } from '/kit/js/stars.js';
import { confirmDialog, openModal, toast } from '/kit/js/ui.js';
import { addToWatchlist, filmLink, poster } from './film.js';
import { arrow, attempt, groupRow, invitationRow } from './groups.js';
import { bindPeriod, count, inPeriod, periodBar, periodLink, readPeriod, stars, yearsOf } from './rated.js';
import { ICONS } from './status.js';

const SHARED = 'Ihr seht dann beide, was der andere gesehen hat, mit Tag und Sternen, auch alles von früher. Notizen, Watchlist und selbst eingetragene Titel bleiben privat.';
const STEP = 20; // So viele Zeilen zeigt die Seite eines Freundes auf einmal.
const friendLink = (person) => `#/freund/${person.id}`;
const day = (iso) => new Date(`${iso}T12:00`).toLocaleDateString('de-DE', { day: 'numeric', month: 'long', year: 'numeric' });

/** Zeile einer Anfrage, hier und unter „Neu für dich“. Die Knöpfe verbindet bindRequests. */
export const requestRow = (person) => html`
  <li class="list-row friend-request"><span class="grow film-main"><span class="list-row-title">${person.name}</span><span class="meta-label">möchte Gesehenes mit dir teilen</span></span>
    <span class="row"><button type="button" class="btn" data-accept="${person.id}" aria-label="Anfrage von ${person.name} annehmen">Annehmen</button><button type="button" class="btn btn--quiet" data-decline="${person.id}" aria-label="Anfrage von ${person.name} ablehnen">Ablehnen</button></span></li>`;

export const requestSection = (people) => (people.length ? html`
  <section class="stack stack--tight"><h2 class="shelf-title">Anfragen</h2><p class="body-copy">${SHARED}</p><ul class="list">${people.map(requestRow)}</ul></section>` : '');

/** load() zeigt danach den neuen Stand. */
export function bindRequests(root, people, load) {
  const bind = (key, work, text) => {
    for (const btn of root.querySelectorAll(`[data-${key}]`)) {
      const person = people.find((p) => p.id === Number(btn.dataset[key]));
      btn.addEventListener('click', async () => {
        btn.disabled = true;
        if (await attempt(() => work(person))) toast(text(person), { kind: 'ok' });
        await load();
        $('h1', root)?.focus({ preventScroll: true });
      });
    }
  };
  bind('accept', (p) => api.post(`/api/friends/${p.id}/accept`), (p) => `Du teilst jetzt mit ${p.name}.`);
  bind('decline', (p) => api.del(`/api/friends/${p.id}`), (p) => `Abgelehnt. Du kannst ${p.name} später selbst fragen.`);
}

const friendRow = (f) => html`
  <li><a class="list-row group-row" href="${friendLink(f)}"><span class="grow film-main"><span class="list-row-title">${f.name}</span><span class="meta-label">${f.titles ? `${count(f.titles, 'Titel', 'Titel')} gesehen` : 'Noch nichts gesehen'}</span></span>${arrow}</a></li>`;

const waitingRow = (p) => html`
  <li class="list-row"><span class="grow film-main"><span class="list-row-title">${p.name}</span><span class="meta-label">Wartet auf Antwort</span></span>
    <button type="button" class="icon-btn" data-withdraw="${p.id}" aria-label="Anfrage an ${p.name} zurückziehen" title="Zurückziehen"><span aria-hidden="true">✕</span></button></li>`;

/** Was man selbst mit dem Titel gemacht hat. */
const mine = (e) => (e.my_rating ? `Du: ${stars(e.my_rating)} ★` : e.i_saw ? 'Hast du auch gesehen' : e.i_want ? 'Auf deiner Watchlist' : '');

/** who nennt den Freund, auf seiner eigenen Seite fehlt er. */
const watchedRow = (e, i, who) => html`
  <li class="list-row">
    <a class="grow film-link" href="${filmLink(e)}">${poster(e)}<span class="grow film-main"><span class="list-row-title">${e.title}</span>
      <span class="meta-label">${[who && e.friend, e.season ? `Staffel ${e.season}` : e.kind === 'serie' && 'Serie', day(e.watched_on)].filter(Boolean).join(' · ')}</span>
      ${mine(e) ? html`<span class="meta-label">${mine(e)}</span>` : ''}</span>${starsText(e.rating)}</a>
    ${e.i_saw || e.i_want ? '' : html`<button type="button" class="icon-btn group-add" data-add="${i}" aria-label="„${e.title}“ vormerken" title="Vormerken">${ICONS.watchlist}</button>`}</li>`;

/** draw() zeichnet neu, nachdem ein Titel vorgemerkt ist. */
function bindAdd(root, shown, all, draw) {
  for (const btn of root.querySelectorAll('[data-add]')) {
    btn.addEventListener('click', async () => {
      const film = shown[btn.dataset.add];
      btn.disabled = true;
      if (!await attempt(() => addToWatchlist(film))) { btn.disabled = false; return; }
      for (const e of all) if (e.kind === film.kind && e.tmdb_id === film.tmdb_id) e.i_want = true;
      draw();
      root.querySelectorAll('.film-link')[btn.dataset.add]?.focus({ preventScroll: true });
    });
  }
}

function openAsk(people, load) {
  const modal = openModal({
    title: 'Freund hinzufügen', size: 'small',
    body: html`<div class="stack">
      ${people.length ? html`<ul class="list">${people.map((p) => html`<li class="list-row"><span class="grow film-main"><span class="list-row-title">${p.name}</span></span><button type="button" class="btn" data-ask="${p.id}" aria-label="${p.name} fragen">Fragen</button></li>`)}</ul><p class="hint">${SHARED}</p>`
        : html`<p class="body-copy">Fragen kannst du alle, die Movies schon einmal geöffnet haben. Gerade ist niemand mehr übrig.</p>`}</div>`,
  });
  for (const btn of modal.el.querySelectorAll('[data-ask]')) {
    btn.addEventListener('click', async () => {
      btn.disabled = true;
      const person = people.find((p) => p.id === Number(btn.dataset.ask));
      if (!await attempt(() => api.post('/api/friends', { user_id: person.id }))) { btn.disabled = false; return; }
      modal.close();
      toast(`${person.name} ist gefragt.`, { kind: 'ok' });
      await load();
    });
  }
}

export async function friendsView({ root, signal }) {
  const load = async () => {
    if (signal.aborted) return;
    const [{ friends, incoming, outgoing, people }, feed, { groups }] = await Promise.all([api.get('/api/friends', { signal }), api.get('/api/friends/feed', { signal }), api.get('/api/groups', { signal })]);
    const invitations = groups.filter((g) => !g.joined);
    const joined = groups.filter((g) => g.joined);
    render(root, html`
      <div class="page-head"><h1 class="section-title" tabindex="-1">Freunde</h1><button type="button" class="btn btn--primary" data-new>Freund hinzufügen</button></div>
      <div class="split">
        <div class="stack stack--loose">
          ${requestSection(incoming)}
          ${friends.length || outgoing.length ? html`<section class="stack stack--tight"><h2 class="shelf-title">Deine Freunde</h2><ul class="list">${friends.map(friendRow)}${outgoing.map(waitingRow)}</ul></section>` : ''}
          ${friends.length ? html`<section class="stack stack--tight" data-feed></section>` : ''}
          ${friends.length || incoming.length || outgoing.length ? '' : emptyState({ title: 'Noch keine Freunde', text: 'Füge jemanden hinzu. Sagt er zu, seht ihr gegenseitig, was ihr gesehen habt und wie ihr es fandet.' })}
        </div>
        <section class="stack stack--tight"><h2 class="shelf-title">Gruppen</h2>
          ${groups.length ? html`<ul class="list">${invitations.map(invitationRow)}${joined.map(groupRow)}</ul>` : html`<p class="body-copy">Legt eure Watchlists zusammen und sucht gemeinsam einen Film aus.</p>`}
          <div><a class="btn" href="#/gruppen">${groups.length ? 'Alle Gruppen' : 'Zu den Gruppen'}</a></div></section>
      </div>`);
    $('[data-new]', root).addEventListener('click', () => openAsk(people, load));
    bindRequests(root, incoming, load);
    for (const btn of root.querySelectorAll('[data-withdraw]')) {
      btn.addEventListener('click', async () => {
        btn.disabled = true;
        if (await attempt(() => api.del(`/api/friends/${btn.dataset.withdraw}`))) toast('Anfrage zurückgezogen.', { kind: 'ok' });
        await load();
        $('h1', root)?.focus({ preventScroll: true });
      });
    }
    if (friends.length) drawFeed($('[data-feed]', root), feed);
  };

  function drawFeed(el, { entries, more }) {
    const draw = () => {
      render(el, html`<h2 class="shelf-title">Zuletzt gesehen</h2>
        ${entries.length ? html`<ul class="list">${entries.map((e, i) => watchedRow(e, i, true))}</ul>` : html`<p class="body-copy">Deine Freunde haben noch nichts eingetragen.</p>`}
        ${more ? html`<div><button type="button" class="btn" data-more>Ältere anzeigen</button></div>` : ''}`);
      bindAdd(el, entries, entries, draw);
      $('[data-more]', el)?.addEventListener('click', async (e) => {
        e.target.disabled = true;
        const first = entries.length;
        const ok = await attempt(async () => {
          const next = await api.get(`/api/friends/feed?offset=${first}`, { signal });
          entries = [...entries, ...next.entries];
          more = next.more;
        });
        if (signal.aborted) return;
        if (!ok) { e.target.disabled = false; return; }
        draw();
        el.querySelectorAll('.film-link')[first]?.focus({ preventScroll: true });
      });
    };
    draw();
  }

  await load();
}

/** Jeder Film, jede Serie und jede Staffel einmal: der neueste Tag mit den neuesten Sternen. */
function once(entries) {
  const titles = new Map();
  for (const e of entries) {
    const key = [e.kind, e.tmdb_id, e.season].join();
    const known = titles.get(key);
    if (!known) titles.set(key, { ...e });
    else known.rating ??= e.rating;
  }
  return [...titles.values()];
}

export async function friendView({ root, params, query, signal }) {
  const friend = await api.get(`/api/friends/${params.id}`, { signal });
  const all = friend.entries;
  const years = yearsOf(all);
  const period = { ...readPeriod(query, years), sort: query.get('sort') === 'sterne' ? 'sterne' : '' };
  const path = friendLink(friend);
  let shown = STEP;

  const draw = () => {
    const titles = once(inPeriod(all, period));
    if (period.sort) titles.sort((a, b) => (b.rating ?? 0) - (a.rating ?? 0));
    const visible = titles.slice(0, shown);
    render(root, html`
      <div class="page-head"><h1 class="section-title" tabindex="-1">${friend.name}</h1><span class="meta-label" role="status">${count(titles.length, 'Eintrag', 'Einträge')}</span></div>
      <div class="stack stack--loose narrow">
        ${all.length ? html`<div class="stack stack--tight">${periodBar(period, years)}
          <div><div class="seg-group" role="group" aria-label="Reihenfolge"><button type="button" data-sort="" aria-pressed="${!period.sort}">Neueste</button><button type="button" data-sort="sterne" aria-pressed="${!!period.sort}">Beste Sterne</button></div></div></div>` : ''}
        ${titles.length ? html`<ul class="list">${visible.map((e, i) => watchedRow(e, i, false))}</ul>` : emptyState({ title: 'Nichts dabei', text: `Hier steht, was ${friend.name} gesehen hat.` })}
        ${visible.length < titles.length ? html`<div><button type="button" class="btn" data-more>Weitere anzeigen</button></div>` : ''}
        <div><button type="button" class="btn btn--quiet" data-end>Nicht mehr teilen</button></div>
      </div>`);
    if (all.length) bindPeriod(root, path, period, () => { shown = STEP; draw(); });
    for (const btn of root.querySelectorAll('[data-sort]')) {
      btn.addEventListener('click', () => {
        period.sort = btn.dataset.sort;
        shown = STEP;
        history.replaceState(null, '', periodLink(path, period));
        draw();
        $(`[data-sort="${period.sort}"]`, root).focus({ preventScroll: true });
      });
    }
    bindAdd(root, visible, all, draw);
    $('[data-more]', root)?.addEventListener('click', () => {
      const first = shown;
      shown += STEP;
      draw();
      root.querySelectorAll('.film-link')[first]?.focus({ preventScroll: true });
    });
    $('[data-end]', root).addEventListener('click', async () => {
      if (!await confirmDialog({ title: `Nicht mehr mit ${friend.name} teilen?`, message: 'Ihr seht dann beide nichts mehr voneinander. Zurück geht es nur mit einer neuen Anfrage. Eure Gruppen bleiben.', confirmLabel: 'Nicht mehr teilen', danger: true })) return;
      if (!await attempt(() => api.del(`/api/friends/${friend.id}`))) return;
      toast(`Du teilst nicht mehr mit ${friend.name}.`, { kind: 'ok' });
      location.hash = '#/freunde';
    });
  };
  draw();
}
