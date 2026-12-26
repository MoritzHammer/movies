// Titel ganz entfernen oder dem richtigen Film oder der richtigen Serie zuordnen.
import { api } from '/kit/js/api.js';
import { $, html } from '/kit/js/dom.js';
import { openModal, toast } from '/kit/js/ui.js';
import { filmLink } from './film.js';
import { mountSearch } from './search.js';

const mine = (film) => `/api/titles/${film.kind}/${film.tmdb_id}/mine`;

/** Nimmt den Titel mit allen Einträgen aus der Sammlung. */
export async function removeTitle(film, onChanged) {
  await api.del(mine(film));
  toast(`„${film.title}“ ist aus deiner Sammlung entfernt.`, {
    actionLabel: 'Rückgängig',
    onAction: async () => { await api.post(`${mine(film)}/restore`); await onChanged(); },
  });
  await onChanged();
}

/** Sucht den richtigen Titel und hängt alles dorthin um. Danach steht man auf dessen Seite. */
export async function openCorrect(film) {
  const modal = openModal({
    title: 'Falscher Titel?',
    body: html`<div class="stack"><p class="body-copy">Such den richtigen Titel. Datum, Sterne und Notiz ziehen von „${film.title}“ dorthin um.</p><div class="stack search-dialog"></div></div>`,
  });
  let busy = false;
  const stop = mountSearch($('.search-dialog', modal.el), {
    onPick: async (right) => {
      if (busy) return;
      busy = true;
      try {
        await api.put(mine(film), { kind: right.kind, tmdb_id: right.tmdb_id });
        modal.close();
        location.hash = filmLink(right);
        toast(`Alles steht jetzt bei „${right.title}“.`, {
          kind: 'ok',
          actionLabel: 'Rückgängig',
          onAction: async () => { await api.post(`${mine(film)}/restore`); location.hash = filmLink(film); },
        });
      } catch (err) {
        toast(err.message, { kind: 'error' });
      }
      busy = false;
    },
  });
  $('[data-query]', modal.el).focus();
  await modal.done;
  stop();
}
