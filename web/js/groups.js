// Gruppen mit gemeinsamer Watchlist, nach dem Vorbild des Lesekreises der Bibliothek. Geteilt wird nur Vorgemerktes, und erst nach der Zusage.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { emptyState } from '/kit/js/shapes.js';
import { confirmDialog, openModal, toast } from '/kit/js/ui.js';
import { addToWatchlist, filmInfo, filmLink, poster } from './film.js';
import { mountFind } from './start-round.js';
import { ICONS } from './status.js';

export const arrow = html`<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M9 5l7 7-7 7"/></svg>`;
const findButtons = html`<button type="button" class="btn" data-find="film">Finde Film</button><button type="button" class="btn" data-find="serie">Finde Serie</button>`;
const count = (n) => (n === 1 ? 'Bisher nur du' : `${n} machen mit`);
const groupLink = (group) => `#/gruppe/${group.id}`;

const SHARED = 'Die Gruppe sieht, was du vorgemerkt hast, und du siehst, was die anderen vorgemerkt haben. Sucht ihr zusammen einen Film, steht dort auch, wer welchen Dienst hat. Tagebuch, Sterne, Notizen und angefangene Serien bleiben privat.';

/** Führt etwas aus und meldet Fehler. Gibt zurück, ob es geklappt hat. */
export async function attempt(work) {
  try {
    await work();
    return true;
  } catch (err) {
    toast(err.message, { kind: 'error' });
    return false;
  }
}

/** Zeile einer Einladung, hier und unter „Neu für dich“. */
export const invitationRow = (group) => html`
  <li><a class="list-row group-row" href="${groupLink(group)}"><span class="grow film-main"><span class="list-row-title">${group.name}</span><span class="meta-label">${group.owner} lädt dich ein</span></span>${arrow}</a></li>`;

/** Auch auf der Seite „Freunde“. */
export const groupRow = (group) => html`
  <li><a class="list-row group-row" href="${groupLink(group)}"><span class="grow film-main"><span class="list-row-title">${group.name}</span><span class="meta-label">${count(group.members)}</span></span>${arrow}</a></li>`;

const nobody = html`<p class="body-copy">Einladen kannst du alle, die Movies schon einmal geöffnet haben. Außer dir war noch niemand hier.</p>`;

function openNew(people) {
  const modal = openModal({
    title: 'Neue Gruppe', size: 'small', focus: '#group-name',
    body: html`<form class="stack">
      <div class="field"><label for="group-name">Name</label><input class="input" id="group-name" required maxlength="60" autocomplete="off" placeholder="Zum Beispiel Filmabend"></div>
      ${people.length ? html`<fieldset class="field"><legend>Wer soll mitmachen?</legend>${people.map((p) => html`<label class="group-pick"><input type="checkbox" value="${p.id}">${p.name}</label>`)}</fieldset>` : nobody}
      <p class="hint">${SHARED}</p>
      <div class="form-actions"><button class="btn btn--primary">Anlegen</button></div></form>`,
  });
  $('form', modal.el).addEventListener('submit', async (e) => {
    e.preventDefault();
    const button = $('.btn--primary', modal.el);
    button.disabled = true;
    const invite = [...modal.el.querySelectorAll('input:checked')].map((box) => Number(box.value));
    const ok = await attempt(async () => {
      const { id } = await api.post('/api/groups', { name: $('#group-name', modal.el).value, invite });
      modal.close();
      location.hash = `#/gruppe/${id}`;
    });
    if (!ok) button.disabled = false;
  });
}

export async function groupsView({ root, signal }) {
  const [{ groups, people }, guest] = await Promise.all([api.get('/api/groups', { signal }), api.get('/api/rounds/guest', { signal })]);
  const invitations = groups.filter((g) => !g.joined);
  const joined = groups.filter((g) => g.joined);
  render(root, html`
    <div class="page-head"><h1 class="section-title">Gruppen</h1><button type="button" class="btn btn--primary" data-new>Neue Gruppe</button></div>
    <div class="stack stack--loose narrow">
      ${invitations.length ? html`<section class="stack stack--tight"><h2 class="shelf-title">Einladungen</h2><ul class="list">${invitations.map(invitationRow)}</ul></section>` : ''}
      ${joined.length ? html`<section class="stack stack--tight"><h2 class="shelf-title">Deine Gruppen</h2><ul class="list">${joined.map(groupRow)}</ul></section>` : ''}
      ${groups.length ? '' : emptyState({ title: 'Noch keine Gruppe', text: 'Legt eure Watchlists zusammen und seht, was ihr alle sehen wollt.' })}
      <section class="stack stack--tight"><h2 class="shelf-title">Mit einem Gast</h2>
        <p class="body-copy">Sucht zu zweit etwas aus. Dein Gast braucht kein Konto, nur den Link, und es zählen deine Dienste.</p>
        <div class="row">${guest ? html`<a class="btn" href="#/finden/${guest}">Weiter suchen</a>` : findButtons}</div></section>
      <div><a class="btn btn--quiet" href="#/entscheidungen">Deine Ja und Nein</a></div>
    </div>`);
  mountFind(root, { guest: true });
  $('[data-new]', root).addEventListener('click', () => openNew(people));
}

/** Mitglieder ansehen, und wer die Gruppe angelegt hat, verwaltet sie hier auch. load() holt den neuen Stand. */
function openMembers(group, load) {
  const modal = openModal({ title: 'Mitglieder', size: 'small', body: html`<div class="stack" data-members></div>` });
  const el = $('[data-members]', modal.el);
  const run = async (work) => {
    for (const b of el.querySelectorAll('button')) b.disabled = true;
    await attempt(work);
    const next = await load();
    if (!next || !el.isConnected) return;
    group = next;
    draw();
    $('[data-close]', modal.el).focus();
  };
  const url = `/api/groups/${group.id}`;
  /** Verlassen und Löschen führen zur Übersicht. „Rückgängig“ führt wieder zurück. */
  const go = async (work, message, undo) => {
    if (!await attempt(work)) return;
    modal.close();
    location.hash = '#/gruppen';
    toast(message, { actionLabel: 'Rückgängig', onAction: async () => { if (await attempt(() => api.post(undo))) location.hash = groupLink(group); } });
  };

  function draw() {
    render(el, html`
      <ul class="list">${group.people.map((p) => html`<li class="list-row"><span class="grow film-main"><span class="list-row-title">${p.name}${p.me ? ' (du)' : ''}</span>
        ${p.is_owner || !p.joined ? html`<span class="meta-label">${p.is_owner ? 'Hat die Gruppe angelegt' : 'Eingeladen'}</span>` : ''}</span>
        ${group.is_owner && !p.me ? html`<button type="button" class="icon-btn" data-kick="${p.id}" aria-label="${p.name} entfernen" title="Entfernen"><span aria-hidden="true">✕</span></button>` : ''}</li>`)}</ul>
      ${group.is_owner ? html`
        ${group.candidates.length ? html`<div class="field"><span class="meta-label">Einladen</span><div class="row">${group.candidates.map((p) => html`<button type="button" class="btn" data-invite="${p.id}">+ ${p.name}</button>`)}</div></div>` : group.people.length === 1 ? nobody : ''}
        <form class="field"><label for="group-name">Name der Gruppe</label><div class="group-rename"><input class="input" id="group-name" required maxlength="60" autocomplete="off" value="${group.name}"><button class="btn">Umbenennen</button></div></form>` : ''}
      <p class="hint">${SHARED}</p>
      <div class="form-actions"><button type="button" class="btn btn--danger" data-end>${group.is_owner ? 'Gruppe löschen' : 'Gruppe verlassen'}</button></div>`);
    for (const btn of el.querySelectorAll('[data-invite]')) {
      btn.addEventListener('click', () => run(() => api.post(`${url}/members`, { user_id: Number(btn.dataset.invite) })));
    }
    for (const btn of el.querySelectorAll('[data-kick]')) {
      btn.addEventListener('click', async () => {
        const person = group.people.find((p) => p.id === Number(btn.dataset.kick));
        // Wer schon zugesagt hat, kommt nur mit neuer Einladung und neuer Zusage zurück.
        if (person.joined && !await confirmDialog({ title: `${person.name} entfernen?`, message: 'Zurück geht es nur mit einer neuen Einladung.', confirmLabel: 'Entfernen', danger: true })) return;
        await run(() => api.del(`${url}/members/${person.id}`));
      });
    }
    $('form', el)?.addEventListener('submit', (e) => {
      e.preventDefault();
      const name = $('#group-name', el).value;
      run(async () => { await api.put(url, { name }); toast('Umbenannt.', { kind: 'ok' }); });
    });
    $('[data-end]', el).addEventListener('click', () => (group.is_owner
      ? go(() => api.del(url), `„${group.name}“ ist gelöscht.`, `${url}/restore`)
      : go(() => api.post(`${url}/leave`), `Du hast „${group.name}“ verlassen.`, `${url}/return`)));
  }
  draw();
}

const card = (film, badge) => html`
  <li><a href="${filmLink(film)}"><span class="visually-hidden">${film.title}</span>${poster(film, 'w342')}${badge}</a></li>`;

export async function groupView({ root, params, signal }) {
  let group;

  const load = async () => {
    if (signal.aborted) return null;
    group = await api.get(`/api/groups/${params.id}`, { signal });
    if (group.joined) drawGroup(); else drawInvitation();
    return group;
  };

  function drawInvitation() {
    render(root, html`
      <div class="page-head"><h1 class="section-title" tabindex="-1">${group.name}</h1></div>
      <div class="stack"><p class="body-copy"><strong>${group.owner} lädt dich ein, eure Watchlists zusammenzulegen.</strong></p>
        <p class="body-copy">${SHARED} Du kannst die Gruppe jederzeit verlassen.</p>
        <div class="row"><button type="button" class="btn btn--primary" data-join>Mitmachen</button><button type="button" class="btn" data-decline>Ablehnen</button></div></div>`);
    $('[data-join]', root).addEventListener('click', async () => {
      if (!await attempt(() => api.post(`/api/groups/${group.id}/join`))) return;
      await load();
      $('h1', root)?.focus({ preventScroll: true });
    });
    $('[data-decline]', root).addEventListener('click', async () => {
      if (!await attempt(() => api.post(`/api/groups/${group.id}/leave`))) return;
      location.hash = '#/gruppen';
      toast('Einladung abgelehnt.', { actionLabel: 'Rückgängig', onAction: async () => { if (await attempt(() => api.post(`/api/groups/${group.id}/return`))) location.hash = groupLink(group); } });
    });
  }

  function drawGroup() {
    const joined = group.people.filter((p) => p.joined);
    const me = joined.find((p) => p.me).id;
    const names = (ids) => joined.filter((p) => !p.me && ids.includes(p.id)).map((p) => p.name).join(', ');
    const all = group.titles.filter((f) => f.wanted_by.length === joined.length);
    const rest = group.titles.filter((f) => f.wanted_by.length < joined.length);
    const others = rest.filter((f) => !f.wanted_by.includes(me));
    const mine = rest.filter((f) => f.wanted_by.includes(me));
    // Bei zweien ist klar, wer fehlt. Sonst steht auf dem Plakat, wie viele es sind.
    const share = (f) => (joined.length > 2 && f.wanted_by.length > 1 ? html`<span class="badge badge--season">${f.wanted_by.length} von ${joined.length}</span>` : '');
    const section = (title, films, list) => (films.length ? html`<section class="stack stack--tight"><div class="row row--between"><h2 class="shelf-title">${title}</h2><span class="meta-label">${films.length} Titel</span></div>${list}</section>` : '');
    const alone = joined.length === 1;
    render(root, html`
      <div class="page-head"><div class="stack stack--tight"><h1 class="section-title" tabindex="-1">${group.name}</h1><p class="meta-label">${alone ? 'Bisher nur du' : `Du, ${names(joined.map((p) => p.id))}`}</p></div>
        <button type="button" class="btn" data-manage>Mitglieder</button></div>
      <div class="stack stack--loose">
        ${alone ? emptyState({ title: 'Noch macht niemand mit', text: group.people.length > 1 ? 'Sobald jemand zusagt, steht hier, was ihr sehen wollt.' : 'Lade unter „Mitglieder“ jemanden ein.' }) : html`
          <section class="tonight-stage" aria-labelledby="find-title"><h2 class="section-title" id="find-title">Was schauen wir?</h2>
            <p class="body-copy">${group.round ? 'Eure Suche läuft.' : 'Jeder wählt Genres und wischt für sich. Danach seht ihr, was ihr beide oder alle wollt.'}</p>
            <div class="row">${group.round ? html`<a class="btn" href="#/finden/${group.round}">Zur Suche</a>` : findButtons}</div></section>
          ${all.length ? section(joined.length === 2 ? 'Wollt ihr beide' : 'Wollt ihr alle', all, html`<ul class="wall">${all.map((f) => card(f, ''))}</ul>`)
            : emptyState({ title: 'Noch kein gemeinsamer Titel', text: others.length ? 'Merke unten etwas vor, dann steht es hier.' : 'Was ihr alle auf der Watchlist habt, steht dann hier.' })}
          ${section('Wollen andere', others, html`<ul class="list">${others.map((f, i) => html`<li class="list-row">
            <a class="grow film-link" href="${filmLink(f)}">${poster(f)}<span class="grow film-main"><span class="list-row-title">${f.title}</span><span class="meta-label">${filmInfo(f)}</span>
              <span class="meta-label">${names(f.wanted_by)}${f.seen ? ' · Hast du schon gesehen' : ''}</span></span></a>
            <button type="button" class="icon-btn group-add" data-add="${i}" aria-label="„${f.title}“ auch vormerken" title="Auch vormerken">${ICONS.watchlist}</button></li>`)}</ul>`)}
          ${section('Hast du vorgemerkt', mine, html`<ul class="wall">${mine.map((f) => card(f, share(f)))}</ul>`)}`}
      </div>`);
    mountFind(root, { group_id: group.id });
    $('[data-manage]', root).addEventListener('click', () => openMembers(group, load));
    for (const btn of root.querySelectorAll('[data-add]')) {
      btn.addEventListener('click', async () => {
        btn.disabled = true;
        if (!await attempt(() => addToWatchlist(others[btn.dataset.add]))) { btn.disabled = false; return; }
        await load();
        $('h1', root)?.focus({ preventScroll: true });
      });
    }
  }

  await load();
}
