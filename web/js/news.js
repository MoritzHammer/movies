// „Neu für dich“: Anfragen von Freunden, zusammen Geschautes, Einladungen in Gruppen, in Jellyfin fertig Geschautes zum Bewerten, neue Staffeln und neue Teile von Filmreihen.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { emptyState } from '/kit/js/shapes.js';
import { toast } from '/kit/js/ui.js';
import { bindRequests, requestSection } from './friends.js';
import { invitationRow } from './groups.js';
import { filmInfo, filmLink, openViewing, poster } from './film.js';
import { bindOffers, offerRow, offerText, takeLabel } from './together.js';

const date = (iso) => new Date(`${iso}T12:00`).toLocaleDateString('de-DE', { dateStyle: 'long' });

const roundText = ({ kind }) => `${kind === 'film' ? 'Film' : 'Serie'} finden`;

const roundRow = (round) => html`
  <li><a class="list-row" href="#/finden/${round.id}"><span class="grow film-main"><span class="list-row-title">${round.group}: ${roundText(round)}</span><span class="meta-label">${round.started_by} wartet auf deine Auswahl</span></span></a></li>`;

/** Zeile über der Sammlung: eine Anfrage, sonst eine Einladung, sonst eine Gruppe, die gerade sucht, sonst zusammen Geschautes, sonst der neueste Vorschlag zum Bewerten, sonst die neueste Staffel oder der neueste Film. Ohne Neues bleibt der Platz leer. */
export function mountNewsHint(el, news, onChanged) {
  const friend = news?.friends?.[0];
  if (friend) {
    render(el, html`<div class="news-hint"><span class="grow film-main"><strong>Anfrage von ${friend.name}</strong><span class="meta-label">Möchte Gesehenes und Sterne mit dir teilen</span></span>
      <a class="btn" href="#/freunde">Ansehen</a></div>`);
    return;
  }
  const invitation = news?.invitations[0];
  if (invitation) {
    render(el, html`<div class="news-hint"><span class="grow film-main"><strong>Einladung: ${invitation.name}</strong><span class="meta-label">${invitation.owner} möchte eure Watchlists zusammenlegen</span></span>
      <a class="btn" href="#/gruppe/${invitation.id}">Ansehen</a></div>`);
    return;
  }
  const round = news?.rounds?.[0];
  if (round) {
    render(el, html`<div class="news-hint"><span class="grow film-main"><strong>${round.group}: ${roundText(round)}</strong><span class="meta-label">${round.started_by} wartet auf deine Auswahl</span></span>
      <a class="btn" href="#/finden/${round.id}">Mitmachen</a></div>`);
    return;
  }
  const offer = news?.together?.[0];
  if (offer) {
    render(el, html`<div class="news-hint"><a class="grow film-link" href="${filmLink(offer)}">${poster(offer)}<span class="grow film-main"><strong>${offer.title} mit ${offer.friend}?</strong><span class="meta-label">${offerText(offer)}</span></span></a>
      <button type="button" class="btn" data-take="0">${takeLabel(offer)}</button></div>`);
    bindOffers(el, news.together, onChanged);
    return;
  }
  const film = news?.seen[0];
  const fresh = news ? freshTitles(news) : [];
  if (!film && !fresh.length) { render(el, html``); return; }
  const others = news.seen.length + fresh.length - 1;
  const more = others > 0 && `${news.more ? 'über ' : ''}${others} ${others === 1 ? 'weiterer Hinweis' : 'weitere Hinweise'}`;
  const [title, text] = film ? [`${film.title} gesehen?`, `Am ${new Date(`${film.watched_on}T12:00`).toLocaleDateString('de-DE', { day: 'numeric', month: 'long' })} in Jellyfin`] : [`${fresh[0].kind === 'film' ? 'Neuer Film' : 'Neue Staffel'}: ${fresh[0].title}`, freshText(fresh[0])];
  render(el, html`<div class="news-hint"><a class="grow film-link" href="#/neu">${poster(film ?? fresh[0])}<span class="grow film-main"><strong>${title}</strong><span class="meta-label">${[text, more].filter(Boolean).join(' · ')}</span></span></a>
    ${film ? html`<button type="button" class="btn" data-log-first>Bewerten</button>` : ''}</div>`);
  $('[data-log-first]', el)?.addEventListener('click', () => openViewing({ film, onChanged }));
}

/** Neue Staffeln und neue Teile von Filmreihen, das Neueste zuerst. */
export const freshTitles = ({ seasons, films }) => [...seasons, ...films].sort((a, b) => b.air_date.localeCompare(a.air_date));

/** „Staffel 4“ oder „Teil 5 von John Wick“ */
export const freshPart = (f) => (f.kind === 'film' ? `Teil ${f.part} von ${f.saga}` : f.first_season === f.last_season ? `Staffel ${f.last_season}` : `Staffel ${f.first_season} bis ${f.last_season}`);

const freshText = (f) => `${freshPart(f)}, seit ${date(f.air_date)}`;

const seenRow = (s, i) => html`
  <li class="list-row">
    <button type="button" class="grow film-link" data-log="${i}">${poster(s)}<span class="grow film-main"><span class="list-row-title">${s.title}</span>
      <span class="meta-label">${filmInfo(s)}</span><span class="meta-label">Gesehen am ${date(s.watched_on)}</span></span></button>
    <button type="button" class="icon-btn" data-hide-seen="${i}" aria-label="„${s.title}“ ausblenden" title="Ausblenden"><span aria-hidden="true">✕</span></button>
  </li>`;

const freshRow = (s, i) => html`
  <li class="list-row">
    <a class="grow film-link" href="${filmLink(s)}">${poster(s)}<span class="grow film-main"><span class="list-row-title">${s.title}</span><span class="meta-label">${freshText(s)}</span></span></a>
    <button type="button" class="icon-btn" data-hide-fresh="${i}" aria-label="„${s.title}“ ausblenden" title="Ausblenden"><span aria-hidden="true">✕</span></button>
  </li>`;

export async function newsView({ root, signal }) {
  const load = async () => {
    if (signal.aborted) return; // „Rückgängig“ geht auch noch, wenn man schon woanders ist.
    const news = await api.get('/api/news', { signal });
    const { friends = [], invitations, rounds = [], together = [], seen, more, jellyfin, problem } = news;
    const fresh = freshTitles(news);
    render(root, html`
      <div class="page-head"><h1 class="section-title" tabindex="-1">Neu für dich</h1></div>
      <div class="stack stack--loose narrow">
        ${problem ? html`<div class="alert-box" role="alert">${problem} <a class="text-link" href="#/settings/dienste">Meine Dienste</a></div>` : ''}
        ${requestSection(friends)}
        ${invitations.length ? html`<section class="stack stack--tight"><h2 class="shelf-title">Einladungen</h2><ul class="list">${invitations.map(invitationRow)}</ul></section>` : ''}
        ${rounds.length ? html`<section class="stack stack--tight"><h2 class="shelf-title">Deine Gruppen suchen</h2><ul class="list">${rounds.map(roundRow)}</ul></section>` : ''}
        ${together.length ? html`<section class="stack stack--tight"><h2 class="shelf-title">Zusammen geschaut</h2><ul class="list">${together.map((o, i) => offerRow(o, i))}</ul></section>` : ''}
        ${seen.length ? html`<section class="stack stack--tight">
          <div class="row row--between"><h2 class="shelf-title">Aus Jellyfin</h2><button type="button" class="btn" data-hide-all>Alle ausblenden</button></div>
          <p class="body-copy">Tippe auf einen Titel und gib Sterne.${more ? ' Danach rücken weitere nach.' : ''}</p>
          <ul class="list">${seen.map(seenRow)}</ul></section>` : ''}
        ${fresh.length ? html`<section class="stack stack--tight"><h2 class="shelf-title">Neue Staffeln und Filme</h2><ul class="list">${fresh.map(freshRow)}</ul></section>` : ''}
        ${!friends.length && !invitations.length && !rounds.length && !together.length && !seen.length && !fresh.length && !problem ? emptyState({ title: 'Nichts Neues', text: `Hier stehen Einladungen${jellyfin ? ', neue Staffeln und Filme und was du in Jellyfin fertig geschaut hast' : ', neue Staffeln deiner Serien und neue Teile deiner Filmreihen'}.`, action: html`<a class="btn" href="#/starts">Kommende Starts</a>` }) : ''}
      </div>`);

    const reload = async () => { await load(); $('h1', root)?.focus({ preventScroll: true }); };
    bindRequests(root, friends, reload);
    bindOffers(root, together, reload);
    const hide = (btn, url, body) => btn.addEventListener('click', async () => {
      btn.disabled = true;
      try {
        const gone = await api.post(url, body);
        toast('Ausgeblendet.', { actionLabel: 'Rückgängig', onAction: async () => { await api.post('/api/news/restore', gone); await load(); } });
      } catch (err) {
        toast(err.message, { kind: 'error' });
      }
      await reload();
    });
    for (const btn of root.querySelectorAll('[data-log]')) btn.addEventListener('click', () => openViewing({ film: seen[btn.dataset.log], onChanged: reload }));
    for (const btn of root.querySelectorAll('[data-hide-seen]')) {
      const { kind, tmdb_id, season, watched_on } = seen[btn.dataset.hideSeen];
      hide(btn, '/api/news/dismiss', { source: 'jellyfin', kind, tmdb_id, season, watched_on });
    }
    for (const btn of root.querySelectorAll('[data-hide-fresh]')) {
      const { kind, tmdb_id, last_season: season } = fresh[btn.dataset.hideFresh];
      hide(btn, '/api/news/dismiss', kind === 'film' ? { source: 'teil', kind, tmdb_id } : { source: 'staffel', kind, tmdb_id, season });
    }
    if (seen.length) hide($('[data-hide-all]', root), '/api/news/dismiss-seen');
  };
  await load();
}
