// Zurück-Link über allen Unterseiten. Er nennt sein Ziel und führt dorthin, wo man herkam, samt Auswahl.
import { $ } from '/kit/js/dom.js';

// Erster Teil der Adresse: Name, Ebene und wohin es ohne Vorgeschichte geht. Ebene 0 sind die Hauptziele.
const PAGES = {
  '': ['Sammlung', 0], tagebuch: ['Tagebuch', 0], suche: ['Suche', 0], statistik: ['Statistik', 0], mehr: ['Mehr', 0],
  neu: ['Neu für dich', 1, 'mehr'], starts: ['Kommende Starts', 1, 'mehr'], dienste: ['Meine Dienste', 1, 'mehr'], darstellung: ['Darstellung', 1, 'mehr'], import: ['Import und Export', 1, 'mehr'],
  rueckblick: ['Jahresrückblick', 1, 'statistik'], bewertungen: ['Deine Bewertungen', 1, 'statistik'], nachholen: ['Nachholen', 1, 'statistik'],
  titel: ['Titel', 2, ''], person: ['Person', 2, ''],
};

function pageOf(hash) {
  const key = hash.replace(/^#?\/?/, '').split(/[/?]/)[0];
  if (!Object.hasOwn(PAGES, key)) return null;
  const [label, level, parent] = PAGES[key];
  return { hash: hash || '#/', label, level, parent };
}

/** Vor dem Router starten, damit der Link schon stimmt, wenn die Seite erscheint. */
export function initBack() {
  const bar = $('#back');
  const link = $('a', bar);
  const from = {}; // Ebene zu der Seite, von der man dorthin kam.

  const show = () => {
    const page = pageOf(location.hash);
    bar.hidden = !page?.level;
    if (bar.hidden) return;
    const target = from[page.level] ?? pageOf(`#/${page.parent}`);
    link.href = target.hash;
    $('[data-label]', link).textContent = target.label;
  };
  addEventListener('hashchange', (e) => {
    const [old, now] = [pageOf(new URL(e.oldURL).hash), pageOf(location.hash)];
    if (old && now && old.level < now.level) from[now.level] = old;
    show();
  });
  show();
}
