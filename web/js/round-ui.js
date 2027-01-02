// „Finde Film“ und „Finde Serie“: Genres wählen, durch Vorschläge wischen, Treffer ansehen. Für die App und für den Gast
// ohne Anmeldung, deshalb nur mit Dateien aus dem Kit und ohne feste Adressen. Was die beiden unterscheidet, kommt als Option.
import { $, html, render } from '/kit/js/dom.js';
import { emptyState, posterShapes } from '/kit/js/shapes.js';
import { toast } from '/kit/js/ui.js';

const EVERY = 4000; // So oft wird beim Warten nachgesehen.
const FEW = 5; // Bei „Bis zum Match“ kommen neue Titel nach, sobald nur noch so viele übrig sind.
const FAR = 80; // So viele Pixel zählt ein Wischen.
/** Die beliebtesten stehen als Knöpfe da, der Rest in der Auswahl daneben. */
const FIRST = { film: [35, 28, 53, 18, 27, 878, 10749, 80, 12], serie: [35, 18, 80, 10759, 10765, 9648, 99, 16, 10751] };

const cross = html`<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" aria-hidden="true"><path d="M5 5l14 14M19 5L5 19"/></svg>`;
const check = html`<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" aria-hidden="true"><path d="M4 13l5 5L20 6"/></svg>`;

const eye = html`<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M2 12s4-7 10-7 10 7 10 7-4 7-10 7S2 12 2 12z"/><circle cx="12" cy="12" r="3"/></svg>`;

const poster = (film, size) => html`<span class="poster" aria-hidden="true" data-title="${film.title}" data-quick="${film.kind}/${film.tmdb_id}">${film.poster ? html`<img src="https://image.tmdb.org/t/p/${size}${film.poster}" alt="" decoding="async" draggable="false">` : posterShapes(film.title)}</span>`;
const decimal = (n) => n.toLocaleString('de-DE', { minimumFractionDigits: 1, maximumFractionDigits: 1 });
/** IMDb, sonst TMDB. Beide gehen bis 10. */
const score = (film) => film.imdb ?? (film.tmdb_votes > 0 ? film.tmdb_rating : 0);
const facts = (film) => [film.year, film.runtime && `${film.runtime} Min.${film.kind === 'serie' ? ' je Folge' : ''}`,
  film.imdb ? `IMDb ${decimal(film.imdb)}` : film.tmdb_votes > 0 && `TMDB ${decimal(film.tmdb_rating)}`].filter(Boolean).join(' · ');
/** „Läuft bei Netflix, WOW (Anna)“. Der Name steht nur bei Diensten, die man selbst nicht hat. */
function where(film) {
  if (film.places.length) return `Läuft bei ${film.places.slice(0, 3).map((p) => (p.mine ? p.name : `${p.name} (${p.others.join(', ')})`)).join(', ')}`;
  return film.shops.length ? `Leihen oder kaufen: ${film.shops.slice(0, 3).join(', ')}` : '';
}
const names = (people) => people.map((p) => p.name).join(', ').replace(/, ([^,]*)$/, ' und $1');

/**
 * client spricht mit dem Server. href(film) macht Titel anklickbar, services führt zu den eigenen Diensten.
 * canLog zeigt „Gesehen“, das den Titel ins eigene Tagebuch einträgt. canLog, again und end gibt es nur für Angemeldete, over(state) zeigt das Ende.
 */
export async function mountRound(root, { client, signal, onLeave, over, href, services, sendLink, canLog, again, end }) {
  let state;
  let timer;
  let editing = false;
  let problem = '';
  let queue = Promise.resolve();
  let fetching = null;
  let dry = false; // Der letzte Versuch hat nichts Neues gebracht.
  const stopWaiting = () => clearTimeout(timer);
  onLeave?.(stopWaiting);

  const noun = (n) => (state.kind === 'film' ? (n === 1 ? 'Film' : 'Filme') : n === 1 ? 'Serie' : 'Serien');
  const title = () => `Finde ${noun(1)}`;
  const withWhom = () => (state.alone ? '' : state.group ? state.group.name : state.link ? 'Mit deinem Gast' : `Mit ${state.started_by}`);
  const head = (side = '', status = '') => html`<div class="page-head"><div class="stack stack--tight"><h1 class="section-title" tabindex="-1">${title()}</h1>${withWhom() || status ? html`<p class="meta-label">${withWhom()}${withWhom() && status ? ' · ' : ''}<span role="status">${status}</span></p>` : ''}</div>${side}</div>`;
  const focusHead = () => $('h1', root)?.focus({ preventScroll: true });
  const linkBox = () => (state.link && !state.people.some((p) => !p.me && p.picked) ? html`<div class="news-hint"><span class="grow film-main"><strong>Hol deinen Gast dazu</strong><span class="meta-label">Der Link gilt einen Tag und nur für diese Suche</span></span><button type="button" class="btn" data-link>Link senden</button></div>` : '');

  /** Führt etwas aus, sperrt solange die Knöpfe und zeigt dann den neuen Stand. */
  const run = async (btn, work, busy) => {
    const label = btn.textContent;
    btn.disabled = true;
    if (busy) btn.textContent = busy;
    try {
      await work();
      return true;
    } catch (err) {
      if (!signal.aborted) toast(err.message, { kind: 'error' });
      return false;
    } finally {
      btn.disabled = false;
      btn.textContent = label;
    }
  };
  const on = (selector, fn) => $(selector, root)?.addEventListener('click', (e) => fn(e.currentTarget));

  const load = async () => {
    const next = await client.get();
    if (signal.aborted) return;
    if (next.over) { stopWaiting(); over(next); return; }
    if (state && state.id !== next.id) editing = false;
    state = next;
    draw();
  };

  /** Sieht nach, was die anderen tun, aber nur, solange die Seite zu sehen ist. */
  const redraw = (next) => {
    if (JSON.stringify(next) === JSON.stringify(state)) return false;
    const focused = root.contains(document.activeElement);
    state = next;
    draw();
    if (focused) focusHead();
    return true;
  };
  const wait = (take = redraw) => {
    stopWaiting();
    if (state.alone || signal.aborted) return;
    timer = setTimeout(async () => {
      if (!document.hidden) {
        try {
          const next = await client.get();
          if (signal.aborted) return;
          if (next.over) { over(next); return; }
          if (take(next)) return;
        } catch (err) {
          if (err.status === 404) { over(err); return; }
        }
      }
      wait(take);
    }, EVERY);
  };

  /** Beim Wischen ändert ein Blick auf die anderen nichts an der Karte. Neue Titel kommen hinten dran, nur ein Match beendet alles. */
  const merge = (next) => {
    if (next.over) { stopWaiting(); over(next); return true; }
    if (next.match_id || next.id !== state.id) return redraw(next);
    const known = new Set(state.films.map((f) => f.tmdb_id));
    state.films.push(...next.films.filter((f) => !known.has(f.tmdb_id)));
    state.people = next.people;
    return false;
  };
  /** Holt Titel nach, auch wenn mehrere Karten zugleich darum bitten nur einmal. */
  const more = () => {
    fetching ??= (async () => {
      const { id, films } = state;
      const before = films.length;
      await queue;
      await client.draw();
      const next = await client.get();
      if (signal.aborted || state.id !== id || state.match_id) return;
      merge(next);
      dry = state.films.length === before;
    })().finally(() => { fetching = null; });
    return fetching;
  };
  const left = () => state.films.filter((f) => f.vote === null).length;

  function drawChoice() {
    const picked = new Set(state.mine ?? []);
    const first = FIRST[state.kind];
    const shown = new Set([...first, ...picked]);
    const label = (id) => state.genres.find((g) => g.id === id).name;
    const own = state.starter && !state.drawn;
    const mine = { size: state.size, buy: state.buy, until_match: state.until_match, unseen: state.unseen };
    const button = state.mine && state.drawn ? 'Weiter' : state.drawn ? 'Mitmachen' : 'Vorschläge holen';
    render(root, html`${head()}
      <div class="stack stack--loose narrow">
        ${problem ? html`<div class="alert-box" role="alert">${problem}</div>` : ''}
        ${linkBox()}
        ${state.starter || state.alone ? '' : html`<p class="body-copy">${state.started_by} sucht ${state.kind === 'film' ? 'einen Film' : 'eine Serie'} für euch. Jeder wischt für sich, danach seht ihr, was ihr alle wollt.</p>`}
        <section class="stack stack--tight"><h2 class="shelf-title" id="round-genres">Worauf hast du Lust?</h2>
          <div class="round-genres" role="group" aria-labelledby="round-genres" data-genres></div><p class="hint">Ohne Auswahl ist dir alles recht.</p></section>
        ${own ? html`<section class="round-options">
          <div class="field"><label for="round-size">Wie viele ${noun(2)}?</label><select class="select" id="round-size">${state.sizes.map((n) => html`<option value="${n}" ${n === state.size && !state.until_match ? 'selected' : ''}>${n}</option>`)}${state.alone ? '' : html`<option value="match" ${state.until_match ? 'selected' : ''}>Bis zum Match</option>`}</select></div>
          <div class="field"><span class="meta-label" id="round-where">Wo?</span><div><div class="seg-group" role="group" aria-labelledby="round-where">
            <button type="button" data-buy="">Im Abo</button><button type="button" data-buy="1">Auch kaufen</button></div></div></div>
          <label class="checkbox-row"><input type="checkbox" data-unseen ${mine.unseen ? html`checked` : ''}><span>Nur Ungesehenes</span></label></section>` : ''}
        <div><button type="button" class="btn btn--primary" data-go>${button}</button></div>
        <p class="hint" data-where></p>
      </div>`);
    const genres = $('[data-genres]', root);
    const drawGenres = () => render(genres, html`${[...shown].map((id) => html`<button type="button" class="btn" data-genre="${id}" aria-pressed="${picked.has(id)}">${label(id)}</button>`)}
      <select class="select" aria-label="Weiteres Genre"><option value="">Weitere …</option>${state.genres.filter((g) => !shown.has(g.id)).map((g) => html`<option value="${g.id}">${g.name}</option>`)}</select>`);
    const toggle = (id) => { if (!picked.delete(id)) picked.add(id); shown.add(id); drawGenres(); $(`[data-genre="${id}"]`, genres).focus({ preventScroll: true }); };
    genres.addEventListener('click', (e) => { const btn = e.target.closest('[data-genre]'); if (btn) toggle(Number(btn.dataset.genre)); });
    genres.addEventListener('change', (e) => { if (e.target.value) toggle(Number(e.target.value)); });
    drawGenres();
    const drawWhere = () => {
      for (const btn of root.querySelectorAll('[data-buy]')) btn.setAttribute('aria-pressed', String(mine.buy === Boolean(btn.dataset.buy)));
      const until = mine.until_match ? 'Es kommen immer neue Vorschläge, bis ihr alle zu demselben Ja sagt. ' : '';
      const text = mine.buy ? 'Es zählt alles, was es in Deutschland zum Streamen, Leihen oder Kaufen gibt.' : state.alone ? 'Es zählt, was bei deinen Diensten läuft.'
        : state.group ? 'Es zählt, was bei mindestens einem von euch läuft.' : `Es zählt, was bei ${state.link ? 'deinen Diensten' : state.started_by} läuft.`;
      const seen = mine.unseen ? (state.alone ? 'Was du schon kennst, fehlt.' : 'Was einer von euch schon kennt, fehlt.') : '';
      render($('[data-where]', root), html`${until}${text} ${own ? seen : ''} ${state.group || state.alone ? 'Zuerst kommt, was auf der Watchlist steht.' : ''} ${services && !mine.buy ? html`<a class="text-link" href="${services}">Meine Dienste</a>` : ''}`);
    };
    for (const btn of root.querySelectorAll('[data-buy]')) btn.addEventListener('click', () => { mine.buy = Boolean(btn.dataset.buy); drawWhere(); });
    drawWhere();
    $('[data-unseen]', root)?.addEventListener('change', (e) => { mine.unseen = e.target.checked; drawWhere(); });
    $('#round-size', root)?.addEventListener('change', (e) => {
      mine.until_match = e.target.value === 'match';
      if (!mine.until_match) mine.size = Number(e.target.value);
      drawWhere();
    });
    on('[data-link]', () => sendLink(state.link));
    on('[data-go]', async (btn) => {
      btn.disabled = true;
      btn.textContent = 'Ich suche …';
      try {
        await client.genres({ genres: [...picked], ...(own ? mine : {}) });
        editing = false;
        dry = false;
        problem = '';
      } catch (err) {
        // Die Auswahl ist oft schon gespeichert, nur gefunden wurde nichts.
        editing = true;
        problem = err.message;
      }
      await load().catch((err) => { btn.disabled = false; btn.textContent = button; toast(err.message, { kind: 'error' }); });
      focusHead();
    });
  }

  function drawWaiting() {
    const missing = state.people.filter((p) => !p.picked);
    render(root, html`${head()}
      <div class="stack narrow">
        ${linkBox()}
        ${missing.length ? html`<p class="body-copy" role="status"><strong>Es fehlt noch: ${names(missing)}.</strong> Sobald alle Genres gewählt haben, geht es los.</p>`
          : html`<p class="body-copy" role="status"><strong>Dazu gab es noch keine Vorschläge.</strong> Versucht es noch einmal oder wählt andere Genres.</p>`}
        <ul class="list">${state.people.map((p) => html`<li class="list-row"><span class="grow">${p.name}${p.me && p.name !== 'Gast' ? ' (du)' : ''}</span><span class="meta-label">${p.picked ? 'Bereit' : 'Wählt noch'}</span></li>`)}</ul>
        <div class="row"><button type="button" class="btn" data-draw>${missing.length ? 'Nicht warten' : 'Noch einmal versuchen'}</button><button type="button" class="btn btn--quiet" data-edit>Genres ändern</button></div>
        ${missing.length ? html`<p class="hint">Wer später kommt, wischt durch dieselben ${noun(2)}.</p>` : ''}
        ${state.link && end ? html`<div><button type="button" class="btn btn--quiet" data-end>Suche beenden</button></div>` : ''}
      </div>`);
    on('[data-link]', () => sendLink(state.link));
    on('[data-edit]', () => { editing = true; draw(); focusHead(); });
    on('[data-draw]', async (btn) => { if (await run(btn, client.draw, 'Ich suche …')) { await load(); focusHead(); } });
    on('[data-end]', (btn) => run(btn, () => end(state)));
    wait();
  }

  function drawSwipe() {
    const { films } = state;
    const at = films.findIndex((f) => f.vote === null);
    const film = films[at];
    const next = films[at + 1];
    const yes = films.filter((f) => f.vote).length;
    const others = state.people.filter((p) => !p.me);
    const alone = state.until_match && others.every((p) => p.done) ? ` · ${names(others)} ${others.length === 1 ? 'wischt' : 'wischen'} nicht mehr` : '';
    render(root, html`${head(html`<button type="button" class="btn" data-stop>Aufhören</button>`, `${state.until_match ? `${noun(1)} ${at + 1}` : `${at + 1} von ${films.length}`}${yes ? ` · ${yes} Ja` : ''}${alone}`)}
      <div class="swipe" data-swipe>
        <article class="swipe-card" aria-label="${film.title}">${poster(film, 'w500')}
          <div class="swipe-text"><h2 class="serif-heading">${href ? html`<a href="${href(film)}" draggable="false">${film.title}</a>` : film.title}</h2>
            <p class="meta-label">${facts(film)}</p>${film.genres ? html`<p class="meta-label">${film.genres}</p>` : ''}
            ${where(film) ? html`<p class="swipe-where">${where(film)}</p>` : ''}${film.listed ? html`<p class="meta-label">Auf deiner Watchlist</p>` : ''}
            ${film.overview ? html`<p class="body-copy swipe-overview">${film.overview}</p>` : ''}</div></article>
        <div class="swipe-actions ${canLog ? 'swipe-actions--seen' : ''}"><button type="button" class="btn" data-vote="no">${cross}Nein</button><button type="button" class="btn swipe-back" data-back ${at ? '' : 'disabled'} aria-label="Einen zurück" title="Einen zurück"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M9 7L4 12l5 5M4 12h10a5 5 0 0 1 0 10h-2"/></svg></button>${canLog ? html`<button type="button" class="btn" data-seen title="Schon gesehen, ohne Datum ins Tagebuch">${eye}Gesehen</button>` : ''}<button type="button" class="btn btn--primary" data-vote="yes">${check}Ja</button></div>
      </div>`);
    if (next?.poster) new Image().src = `https://image.tmdb.org/t/p/w500${next.poster}`;
    const card = $('.swipe-card', root);
    let decided = false;

    /** Der Reihe nach gespeichert, damit bei schnellem Tippen der letzte Stand gilt. */
    const save = (target, vote, seen = false) => {
      const before = target.vote;
      target.vote = vote;
      queue = queue.then(() => client.vote({ tmdb_id: target.tmdb_id, yes: vote, seen })).catch((err) => { target.vote = before; toast(err.message, { kind: 'error' }); });
      if (state.until_match) queue.then(async () => { const next = await client.get(); if (!signal.aborted && !state.match_id) merge(next); }).catch(() => {});
    };
    /** „Gesehen“ zählt hier wie ein Nein und trägt den Titel ins eigene Tagebuch ein. „Einen zurück“ nimmt beides zurück. */
    const decide = async (vote, seen = false) => {
      if (decided) return;
      decided = true;
      const side = ['[data-vote="yes"]', '[data-vote="no"]', '[data-seen]'].find((s) => document.activeElement?.matches(s));
      save(film, vote, seen);
      card.classList.add(seen ? 'is-seen' : vote ? 'is-yes' : 'is-no');
      if (!matchMedia('(prefers-reduced-motion: reduce)').matches) await new Promise((done) => { setTimeout(done, 180); });
      // Inzwischen kann es ein Match geben, dann steht es schon da.
      if (signal.aborted || !card.isConnected) return;
      if (state.until_match && left() <= FEW && !dry) {
        const fetched = more().catch((err) => { if (!left()) toast(err.message, { kind: 'error' }); });
        if (!left()) { $('[role=status]', root).textContent = 'Ich suche weiter …'; await fetched; }
        if (signal.aborted || !card.isConnected) return;
      }
      if (films.some((f) => f.vote === null)) {
        draw();
        if (side) $(side, root)?.focus({ preventScroll: true });
        return;
      }
      await queue;
      await load().catch((err) => toast(err.message, { kind: 'error' }));
      focusHead();
    };
    const back = () => {
      const last = films.slice(0, at).findLast((f) => f.vote !== null);
      if (!last || decided) return;
      save(last, null);
      draw();
      $('[data-vote="yes"]', root).focus({ preventScroll: true });
    };
    for (const btn of root.querySelectorAll('[data-vote]')) btn.addEventListener('click', () => decide(btn.dataset.vote === 'yes'));
    on('[data-seen]', () => decide(false, true));
    on('[data-back]', back);
    on('[data-stop]', async (btn) => { await queue; if (await run(btn, () => client.stop(true))) { await load(); focusHead(); } });
    $('[data-swipe]', root).addEventListener('keydown', (e) => {
      if (e.key === 'ArrowRight') decide(true);
      else if (e.key === 'ArrowLeft') decide(false);
      else return;
      e.preventDefault();
    });

    if (state.until_match) wait(merge);

    // Wischen ist die Abkürzung zu den Knöpfen. Senkrecht bleibt Scrollen (touch-action im CSS).
    let from = null;
    let moved = 0;
    const lean = (x) => {
      moved = x;
      card.style.setProperty('--x', `${x}px`);
      card.style.setProperty('--turn', `${x / 24}deg`);
      for (const btn of root.querySelectorAll('[data-vote]')) btn.classList.toggle('is-near', Math.abs(x) >= FAR && (x > 0) === (btn.dataset.vote === 'yes'));
    };
    card.addEventListener('pointerdown', (e) => { if (e.isPrimary && e.button === 0) { from = e.clientX; moved = 0; } });
    card.addEventListener('pointermove', (e) => {
      if (from === null || decided) return;
      const x = e.clientX - from;
      if (!moved && Math.abs(x) < 10) return;
      if (!moved) { card.setPointerCapture(e.pointerId); card.classList.add('is-moving'); }
      lean(x);
    });
    const release = (done) => {
      if (from === null) return;
      from = null;
      card.classList.remove('is-moving');
      if (done && Math.abs(moved) >= FAR) decide(moved > 0);
      else lean(0);
    };
    card.addEventListener('pointerup', () => release(true));
    card.addEventListener('pointercancel', () => release(false));
    // Nach dem Wischen soll der Titel darunter nicht aufgehen.
    card.addEventListener('click', (e) => { if (decided) e.preventDefault(); }, true);
  }

  const row = (film, badge) => {
    const inner = html`${poster(film, 'w154')}<span class="grow film-main"><span class="list-row-title">${film.title}</span><span class="meta-label">${facts(film)}</span>
      ${where(film) ? html`<span class="meta-label">${where(film)}</span>` : ''}${badge ? html`<span class="meta-label">${badge}</span>` : ''}</span>`;
    return html`<li class="list-row">${href ? html`<a class="grow film-link" href="${href(film)}">${inner}</a>` : html`<span class="grow film-link">${inner}</span>`}</li>`;
  };
  const section = (name, films, badge = () => '', note = 'Die besten zuerst') => (films.length ? html`<section class="stack stack--tight"><div class="row row--between"><h2 class="shelf-title">${name}</h2><span class="meta-label">${note}</span></div><ul class="list">${films.map((f) => row(f, badge(f)))}</ul></section>` : '');

  /** Alle haben zu demselben Ja gesagt. Gefällt es doch nicht, geht es für alle weiter. */
  function drawMatch() {
    const film = state.films.find((f) => f.tmdb_id === state.match_id);
    const earlier = state.films.filter((f) => f.matched_before);
    render(root, html`${head()}
      <div class="stack stack--loose narrow">
        <section class="stack match" aria-labelledby="round-match"><h2 class="shelf-title" id="round-match">Ihr habt ein Match</h2>
          ${poster(film, 'w500')}<div class="swipe-text"><h3 class="serif-heading">${href ? html`<a href="${href(film)}">${film.title}</a>` : film.title}</h3>
            <p class="meta-label">${facts(film)}</p>${where(film) ? html`<p class="swipe-where">${where(film)}</p>` : ''}</div></section>
        <div class="row">${again ? html`<button type="button" class="btn btn--primary" data-again>Neue Suche</button>` : ''}<button type="button" class="btn" data-on>Weiter suchen</button>
          ${state.link && end ? html`<button type="button" class="btn btn--quiet" data-end>Suche beenden</button>` : ''}</div>
        ${section('Davor gefunden', earlier, () => '', '')}
        <p class="hint">Bewertung von IMDb, sonst von TMDB. Wo etwas läuft, stammt von JustWatch.</p>
      </div>`);
    on('[data-on]', async (btn) => { if (await run(btn, () => client.stop(false))) { await load(); focusHead(); } });
    on('[data-again]', (btn) => run(btn, () => again(state)));
    on('[data-end]', (btn) => run(btn, () => end(state)));
    wait();
  }

  function drawResult() {
    const done = state.people.filter((p) => p.done).length;
    const wiping = state.people.filter((p) => p.picked && !p.done);
    const away = state.people.filter((p) => !p.picked);
    const best = [...state.films].sort((a, b) => b.yes - a.yes || score(b) - score(a));
    const all = best.filter((f) => f.yes === done);
    const some = best.filter((f) => f.yes > 1 && f.yes < done);
    const open = left();
    // Alles durch und trotzdem kein Match: Wer mehr will, kann es noch einmal versuchen.
    const retry = state.until_match && !open;
    const missing = [wiping.length && `${names(wiping)} ${wiping.length === 1 ? 'wischt' : 'wischen'} noch.`, away.length && `${names(away)} ${away.length === 1 ? 'macht' : 'machen'} noch nicht mit.`].filter(Boolean).join(' ');
    const ready = state.alone || done > 1;
    const none = state.alone ? { title: 'Nichts dabei', text: 'Nimm andere Genres oder mehr Vorschläge.' } : { title: 'Noch keine Überschneidung', text: retry ? 'Mehr finde ich dazu gerade nicht. Sucht neu, zum Beispiel mit einem Genre mehr.' : open ? 'Wischt noch ein Stück weiter oder sucht neu.' : 'Sucht neu, zum Beispiel mit einem Genre mehr.' };
    render(root, html`${head()}
      <div class="stack stack--loose narrow">
        ${linkBox()}
        ${missing ? html`<p class="body-copy" role="status">${ready ? 'Das ist der Zwischenstand. ' : 'Du bist fertig. '}${missing}</p>` : ''}
        ${!ready ? '' : all.length || some.length ? html`${section(state.alone ? 'Deine Auswahl' : done === 2 ? 'Wollt ihr beide' : 'Wollt ihr alle', all)}${section('Wollen mehrere', some, (f) => `${f.yes} von ${done}`)}` : emptyState(none)}
        <div class="row">${again ? html`<button type="button" class="btn btn--primary" data-again>Neue Suche</button>` : ''}${open || retry ? html`<button type="button" class="btn" data-on>${retry ? 'Noch einmal versuchen' : 'Weiter wischen'}</button>` : ''}
          ${state.link && end ? html`<button type="button" class="btn btn--quiet" data-end>Suche beenden</button>` : ''}</div>
        <p class="hint">Bewertung von IMDb, sonst von TMDB. Wo etwas läuft, stammt von JustWatch.</p>
      </div>`);
    on('[data-link]', () => sendLink(state.link));
    on('[data-on]', async (btn) => {
      dry = false;
      const go = async () => { await client.stop(false); if (retry) await client.draw(); };
      if (!await run(btn, go, retry && 'Ich suche …')) return;
      await load();
      if (retry && !left()) { dry = true; toast('Mehr finde ich gerade nicht.'); }
      focusHead();
    });
    on('[data-again]', (btn) => run(btn, () => again(state)));
    on('[data-end]', (btn) => run(btn, () => end(state)));
    wait();
  }

  function draw() {
    stopWaiting();
    if (!state.mine || (editing && !state.drawn)) drawChoice();
    else if (!state.drawn) drawWaiting();
    else if (state.match_id) drawMatch();
    else if (state.people.find((p) => p.me).done) drawResult();
    else drawSwipe();
  }

  await load();
}
