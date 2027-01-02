// Einstellungen. Aufbau und Reihenfolge gibt das Kit vor, siehe kit/RULES.md, Abschnitt 4.
import { nameOf } from '/kit/js/account.js';
import { html, render } from '/kit/js/dom.js';
import { legalBlock } from '/kit/js/legal.js';
import { appearanceBlocks, backupsBlock, sessionBlock, settingsRoutes, versionBlock, versionValue } from '/kit/js/settings.js';
import { exportBlock, importBlock } from './import.js';
import { jellyfinBlock } from './jellyfin.js';
import { letterboxdBlock } from './letterboxd.js';
import { peopleBlock } from './letterboxd-people.js';
import { sources } from './more.js';
import { servicesBlock } from './streaming.js';

const catchupBlock = {
  id: 'sec-nachtragen', title: 'Nachtragen', hint: 'Früher Gesehenes antippen oder wischen, auch wenn du nur noch das Jahr weißt oder gar kein Datum. „Finde Film“ schlägt dann eher Neues vor.',
  render: (host) => render(host, html`<a class="btn" href="#/nachtragen">Nachtragen öffnen</a>`),
};

const tidyBlock = {
  id: 'sec-aufraeumen', title: 'Aufräumen', hint: 'Gesehenes ohne Sterne bewerten, vormerken oder entfernen.',
  render: (host) => render(host, html`<a class="btn" href="#/aufraeumen">Aufräumen öffnen</a>`),
};

const firstSteps = {
  id: 'sec-erste-schritte', title: 'Erste Schritte',
  render: (host) => render(host, html`<ul class="help-list body-copy">
    <li>Mit „+ Film“ trägst du ein, was du gesehen hast, oder merkst etwas vor.</li>
    <li>Was du früher gesehen hast, tippst du unter Werkzeuge, „Nachtragen“ schnell an.</li>
    <li>Halte ein Plakat gedrückt oder klicke mit rechts: Dann bewertest du, ohne die Seite zu öffnen.</li>
    <li>Priorität, Jahr und Stand stehen auf der Seite eines Titels unter „Planen“.</li>
  </ul>`),
};

const sourcesBlock = { id: 'sec-quellen', title: 'Datenquellen', render: (host) => render(host, html`<div class="stack">${sources}</div>`) };

// Ohne title: Im Browser-Tab steht immer nur „Movies“.
export const settings = settingsRoutes({
  konto: { value: nameOf, blocks: [sessionBlock()] },
  darstellung: { blocks: appearanceBlocks() },
  tools: { value: () => 'Import, Export', blocks: [catchupBlock, importBlock, letterboxdBlock, peopleBlock, exportBlock, tidyBlock] },
  more: [{ key: 'dienste', name: 'Meine Dienste', blocks: [servicesBlock, jellyfinBlock] }],
  hilfe: { value: versionValue, blocks: [firstSteps, sourcesBlock, legalBlock(), versionBlock({ releaseUrl: (v) => `https://github.com/MoritzHammer/movies/releases/tag/v${v}` })] },
  verwaltung: { blocks: [{ ...backupsBlock(), hint: 'Entstehen vor jedem Update der Datenbank und wenn du hier tippst. Jede wird nach dem Schreiben geprüft. Bewahre ab und zu eine an einem anderen Ort auf.' }] },
}).map(({ title, ...route }) => route);
