// „Darstellung“: Tag, Nacht, System oder Bunt und der Hintergrund. Beides merkt sich nur dieses Gerät.
import { renderBackgroundPicker } from '/kit/js/backgrounds.js';
import { $, html, render } from '/kit/js/dom.js';
import { getTheme, isBunt, syncThemeButtons } from '/kit/js/theme.js';

const THEMES = [['day', 'Tag'], ['night', 'Nacht'], ['system', 'System'], ['bunt', 'Bunt']];

export const themeName = () => new Map(THEMES).get(isBunt() ? 'bunt' : getTheme());

export function appearanceView({ root }) {
  render(root, html`
    <div class="page-head"><h1 class="section-title">Darstellung</h1></div>
    <div class="stack narrow">
      <section class="panel stack" aria-labelledby="theme-title">
        <h2 class="panel-title" id="theme-title">Modus</h2>
        <p class="hint">Gilt sofort und nur auf diesem Gerät. Bunt legt mehr Farbe über Tag oder Nacht.</p>
        <div><div class="seg-group" role="group" aria-labelledby="theme-title">${THEMES.map(([key, label]) => html`<button type="button" data-theme="${key}">${label}</button>`)}</div></div>
      </section>
      <section class="panel stack" aria-labelledby="background-title">
        <h2 class="panel-title" id="background-title">Hintergrund</h2>
        <div data-background></div>
      </section>
    </div>`);
  syncThemeButtons();
  renderBackgroundPicker($('[data-background]', root));
}
