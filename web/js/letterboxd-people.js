// Leute bei Letterboxd: wessen Bewertungen bei „Entdecken“ stehen. Die Namen trägt man selbst ein, Letterboxd gibt die Liste nicht heraus.
import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { toast } from '/kit/js/ui.js';
import { focusTitle } from './block.js';

const PATH = '/api/letterboxd/people';

const personRow = (p) => html`
  <li class="list-row"><a class="grow film-link" href="https://letterboxd.com/${p.username}/" target="_blank" rel="noopener"><span class="grow film-main"><span class="list-row-title">${p.name}</span>
      ${p.name.toLowerCase() === p.username ? '' : html`<span class="meta-label">${p.username}</span>`}${p.problem ? html`<span class="meta-label">${p.problem}</span>` : ''}</span></a>
    <button type="button" class="icon-btn" data-remove="${p.username}" aria-label="${p.name} entfernen" title="Entfernen"><span aria-hidden="true">✕</span></button></li>`;

const view = (people, left) => html`
  <p class="body-copy">Die letzten Bewertungen dieser Leute stehen bei „Entdecken“. Ihr Profil muss öffentlich sein.</p>
  ${people.length ? html`<ul class="list">${people.map(personRow)}</ul>` : ''}
  <form class="stack" data-add>
    <div class="field"><label for="letterboxd-people">Namen oder Links zu Profilen</label>
      <textarea class="textarea" id="letterboxd-people" required maxlength="5000" autocomplete="off" autocapitalize="none" spellcheck="false" aria-describedby="letterboxd-people-hint">${left}</textarea>
      <p class="hint" id="letterboxd-people-hint">Einer je Zeile oder mit Komma. Es zählt der Name aus der Adresse des Profils, nicht der angezeigte.</p></div>
    <div><button class="btn">Hinzufügen</button></div>
  </form>`;

export const peopleBlock = { id: 'sec-letterboxd-leute', title: 'Leute bei Letterboxd', fold: true, render: mountPeople };

async function mountPeople(host, { signal }) {
  const el = $('.stack', render(host, html`<div class="stack"></div>`));
  // left: was sich nicht zuordnen ließ und zum Verbessern stehen bleibt.
  const load = async (left = '') => {
    if (signal.aborted) return;
    let people;
    try {
      people = await api.get(PATH, { signal });
    } catch (err) {
      if (!signal.aborted) render(el, html`<div class="alert-box" role="alert">${err.message}</div>`);
      return;
    }
    render(el, view(people, left));
    $('[data-add]', el).addEventListener('submit', add);
    for (const btn of el.querySelectorAll('[data-remove]')) btn.addEventListener('click', () => remove(people.find((p) => p.username === btn.dataset.remove), btn));
  };
  const add = async (e) => {
    e.preventDefault();
    const btn = $('button', e.currentTarget);
    btn.disabled = true;
    try {
      const { added, unknown } = await api.post(PATH, { names: $('#letterboxd-people', el).value });
      const done = added ? `${added} ${added === 1 ? 'Person' : 'Personen'} hinzugefügt.` : '';
      const missing = unknown.length ? `Nicht gefunden: ${unknown.join(', ')}.` : '';
      toast([done, missing].filter(Boolean).join(' ') || 'Die stehen schon in der Liste.', { kind: missing ? 'error' : 'ok' });
      await load(unknown.join('\n'));
      if (signal.aborted) return;
      if (missing) $('#letterboxd-people', el)?.focus(); else focusTitle(el);
    } catch (err) {
      btn.disabled = false;
      toast(err.message, { kind: 'error' });
    }
  };
  const remove = async ({ username, name }, btn) => {
    btn.disabled = true;
    try {
      await api.del(`${PATH}/${username}`);
      toast(`${name} entfernt.`, { actionLabel: 'Rückgängig', onAction: async () => { await api.post(PATH, { names: username }); await load(); } });
      await load();
      if (!signal.aborted) focusTitle(el);
    } catch (err) {
      btn.disabled = false;
      toast(err.message, { kind: 'error' });
    }
  };
  await load();
}
