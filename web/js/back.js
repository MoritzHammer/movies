// Zurück-Link über allen Unterseiten. Er nennt sein Ziel und führt dorthin, wo man herkam, samt Auswahl.
import { $ } from '/kit/js/dom.js';

// Erster Teil der Adresse: Name, Ebene und wohin es ohne Vorgeschichte geht. Ebene 0 sind die Hauptziele.
const PAGES = {
  '': ['Sammlung', 0], tagebuch: ['Tagebuch', 0], suche: ['Suche', 0], entdecken: ['Entdecken', 0], mehr: ['Mehr', 0],
  statistik: ['Statistik', 1, 'mehr'], freunde: ['Freunde', 1, 'mehr'], gruppen: ['Gruppen', 1.5, 'freunde'], jahr: ['Jahres-Watchlist', 1, 'mehr'], neu: ['Neu für dich', 1, 'mehr'], starts: ['Kommende Starts', 1, 'mehr'], teilen: ['Regale teilen', 1, 'mehr'], settings: ['Einstellungen', 1, 'mehr'],
  heute: ['Was schauen wir heute?', 1, 'entdecken'],
  rueckblick: ['Jahresrückblick', 2, 'statistik'], top: ['Top 10', 2, 'statistik'], bewertungen: ['Deine Bewertungen', 2, 'statistik'], tierlist: ['Tierlist', 2, 'statistik'],
  freund: ['Freund', 2, 'freunde'], gruppe: ['Gruppe', 2, 'gruppen'], entscheidungen: ['Ja und Nein', 2, 'gruppen'],
  // Von einer Gruppe aus eine Ebene tiefer, aber noch über der Seite eines Titels.
  finden: ['Suche', 2.5, 'entdecken'],
  aufraeumen: ['Aufräumen', 2, 'settings/werkzeuge'], nachtragen: ['Nachtragen', 2, 'settings/werkzeuge'],
  titel: ['Titel', 3, ''], person: ['Person', 3, ''],
};

// Stehen am Handy unter „Mehr“, am Rechner in der Kopfzeile.
const HEADER = ['statistik', 'freunde'];

function pageOf(hash) {
  const key = hash.replace(/^#?\/?/, '').split(/[/?]/)[0];
  if (!Object.hasOwn(PAGES, key)) return null;
  const [label, level, parent] = PAGES[key];
  return { key, hash: hash || '#/', label, level, parent };
}

const from = {}; // Ebene zu der Seite, von der man dorthin kam.
const originOf = (page) => from[page.level] ?? pageOf(`#/${page.parent}`);

/** Das Hauptziel, von dem aus man auf diese Seite kam. Es bleibt in der Navigation markiert. */
export function originTab() {
  let page = pageOf(location.hash);
  while (page.level && !HEADER.includes(page.key)) page = originOf(page);
  return page.key || 'sammlung';
}

/** Vor dem Router starten, damit der Link schon stimmt, wenn die Seite erscheint. */
export function initBack() {
  const bar = $('#back');
  const link = $('a', bar);

  const show = () => {
    const page = pageOf(location.hash);
    // Die Einstellungen und die Vorschau eines Regals bringen ihren eigenen Zurück-Link mit.
    bar.hidden = !page?.level || page.key === 'settings' || page.hash.startsWith('#/teilen?');
    // Am Rechner stehen sie in der Kopfzeile und sind dort selbst Hauptziele.
    bar.classList.toggle('back--phone', HEADER.includes(page?.key));
    if (bar.hidden) return;
    const target = originOf(page);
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
