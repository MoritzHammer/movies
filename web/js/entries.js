import { api } from '/kit/js/api.js';
import { $, html, render } from '/kit/js/dom.js';
import { mountStars, starsText } from '/kit/js/stars.js';
import { openModal, toast } from '/kit/js/ui.js';

const day = (iso) => new Date(iso).toLocaleDateString('de-DE', { day: '2-digit', month: '2-digit', year: 'numeric' });

export async function entriesView({ root, signal }) {
  const load = async () => {
    const entries = await api.get('/api/entries', { signal });
    render(root, html`
      <div class="page-head"><h1 class="section-title">Einträge</h1><span class="meta-label">${entries.length} gesamt</span></div>
      ${entries.length ? html`<ul class="list">${entries.map((e) => html`
        <li><button type="button" class="list-row" data-id="${e.id}" title="Eintrag bearbeiten">
          <span class="grow entry-main"><span class="list-row-title">${e.title}</span><span class="meta-label">${day(e.created_at)}</span></span>
          ${starsText(e.rating)}
        </button></li>`)}</ul>` : html`
        <div class="state-box"><h2 class="panel-title">Noch keine Einträge</h2><p class="body-copy">Mit „+ Eintrag“ legst du den ersten an.</p></div>`}`);
    $('.list', root)?.addEventListener('click', (e) => {
      const btn = e.target.closest('[data-id]');
      if (btn) openEntry({ entry: entries.find((x) => x.id === Number(btn.dataset.id)), onSaved: load });
    });
  };
  await load();
}

export function openEntry({ entry = null, onSaved }) {
  let rating = entry?.rating ?? null;
  const modal = openModal({
    title: entry ? 'Eintrag bearbeiten' : 'Neuer Eintrag',
    size: 'small',
    focus: '#entry-title',
    body: html`
      <form class="stack">
        <div class="field"><label for="entry-title">Titel</label><input class="input" id="entry-title" required maxlength="200" autocomplete="off" value="${entry?.title}"></div>
        <div data-stars></div>
        <div class="form-actions">
          ${entry ? html`<button type="button" class="btn btn--danger" data-delete>Löschen</button>` : ''}
          <button class="btn btn--primary">Speichern</button>
        </div>
      </form>`,
  });
  mountStars($('[data-stars]', modal.el), { value: rating, onChange: (v) => { rating = v; } });

  const save = async (work) => {
    const buttons = modal.el.querySelectorAll('.form-actions button');
    for (const b of buttons) b.disabled = true;
    try {
      await work();
      modal.close();
      await onSaved();
    } catch (err) {
      for (const b of buttons) b.disabled = false;
      if (err.name !== 'AbortError') toast(err.message, { kind: 'error' });
    }
  };
  $('form', modal.el).addEventListener('submit', (e) => {
    e.preventDefault();
    const body = { title: $('#entry-title', modal.el).value, rating };
    save(() => (entry ? api.put(`/api/entries/${entry.id}`, body) : api.post('/api/entries', body)));
  });
  $('[data-delete]', modal.el)?.addEventListener('click', () => save(async () => {
    await api.del(`/api/entries/${entry.id}`);
    toast('Eintrag gelöscht.', { actionLabel: 'Rückgängig', onAction: async () => { await api.post(`/api/entries/${entry.id}/restore`); await onSaved(); } });
  }));
}
