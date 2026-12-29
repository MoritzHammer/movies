// Priorität von 1 bis 10 wie in der Bibliothek: was als Nächstes dran ist und was man bald wieder schauen will.
import { api } from '/kit/js/api.js';
import { html } from '/kit/js/dom.js';
import { toast } from '/kit/js/ui.js';

/** Je Status die Beschriftung und was 10 bedeutet. Angefangenes hat keine Priorität. */
const FIELDS = { watchlist: ['Priorität (1 bis 10)', 'Als Nächstes'], gesehen: ['Wann wieder schauen? (1 bis 10)', 'Bald wieder'] };

let fields = 0; // Das Schnellmenü kann über einer Seite liegen, auf der schon ein Feld steht.

export function priorityField(film, status) {
  if (!FIELDS[status]) return '';
  const [label, high] = FIELDS[status];
  const id = `priority-${++fields}`;
  const hint = { 10: ` (${high})`, 1: ' (Irgendwann)' };
  return html`<div class="field"><label for="${id}">${label}</label><select class="select" id="${id}" data-priority="1">
    <option value="">Ohne Priorität</option>
    ${Array.from({ length: 10 }, (_, i) => 10 - i).map((n) => html`<option value="${n}" ${film.priority === n ? 'selected' : ''}>${n} / 10${hint[n] ?? ''}</option>`)}</select></div>`;
}

export async function savePriority({ kind, tmdb_id }, priority) {
  await api.put('/api/watchlist/priority', { kind, tmdb_id, priority });
  toast(priority ? `Priorität ${priority} von 10 gemerkt.` : 'Priorität entfernt.', { kind: 'ok' });
}

export const priorityBadge = ({ priority }) => (priority ? html`<span class="badge badge--mark badge--prio">Prio ${priority}/10</span>` : '');
