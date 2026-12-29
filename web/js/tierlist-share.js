// Die Tierlist als Bild zum Teilen.
import { $, html } from '/kit/js/dom.js';
import { openModal } from '/kit/js/ui.js';
import { color, drawPoster, loadPoster, readyToShare, wrapText } from './canvas.js';

const WIDTH = 1080;
const HEAD = 200;
const LABEL = 190;
const GAP = 8;
const LINE = 4; // Trennlinie zwischen den Rängen
const MAX_HEIGHT = 1920; // So hoch wie ein Handy. Darüber werden die Plakate kleiner.
const [MIN_COLUMNS, MAX_COLUMNS] = [5, 14];

const sans = (size) => `700 ${size}px "Instrument Sans", sans-serif`;
const serif = (size) => `${size}px "Instrument Serif", serif`;

/** So viele Plakate nebeneinander, dass das Bild möglichst auf einen Schirm passt. */
function measure(ranks) {
  for (let columns = MIN_COLUMNS; ; columns++) {
    const width = (WIDTH - LABEL - GAP) / columns - GAP;
    const height = width * 1.5;
    const heights = ranks.map(({ films }) => Math.max(1, Math.ceil(films.length / columns)) * (height + GAP) + GAP);
    const total = Math.round(HEAD + heights.reduce((sum, h) => sum + h + LINE, 0));
    if (total <= MAX_HEIGHT || columns === MAX_COLUMNS) return { columns, width, height, heights, total };
  }
}

async function drawTierlist({ title, ranks }) {
  const { columns, width, height, heights, total } = measure(ranks);
  const canvas = Object.assign(document.createElement('canvas'), { width: WIDTH, height: total, className: 'share-image' });
  const ctx = canvas.getContext('2d');
  const films = ranks.flatMap((r) => r.films);
  const [images] = await Promise.all([Promise.all(films.map(loadPoster)), document.fonts.load(serif(110), title), document.fonts.load(sans(30), ranks.map((r) => r.name).join(''))]);
  const posters = new Map(films.map((film, i) => [film, images[i]]));

  ctx.fillStyle = color('--paper');
  ctx.fillRect(0, 0, WIDTH, total);
  // Bauhaus: Kreis, Viertelkreis und Quadrat oben rechts, wie im Jahresrückblick.
  ctx.fillStyle = color('--red');
  ctx.beginPath(); ctx.arc(WIDTH - 50, 50, 50, 0, 2 * Math.PI); ctx.fill();
  ctx.fillStyle = color('--blue');
  ctx.beginPath(); ctx.moveTo(WIDTH - 100, 0); ctx.arc(WIDTH - 100, 0, 100, Math.PI / 2, Math.PI); ctx.fill();
  ctx.fillStyle = color('--yellow');
  ctx.fillRect(WIDTH - 50, 100, 50, 50);
  ctx.fillStyle = color('--ink');
  ctx.font = sans(32);
  ctx.fillText('Tierlist', 40, 62);
  ctx.font = serif(110);
  ctx.fillText(title, 36, 160);

  let y = HEAD;
  ranks.forEach((rank, i) => {
    ctx.fillStyle = color('--ink');
    ctx.fillRect(0, y, WIDTH, LINE);
    y += LINE;
    ctx.fillStyle = rank.background;
    ctx.fillRect(0, y, LABEL, heights[i]);
    ctx.fillStyle = rank.color;
    ctx.font = sans(30);
    ctx.textAlign = 'center';
    const lines = wrapText(ctx, rank.name, LABEL - 24, 3);
    lines.forEach((line, n) => ctx.fillText(line, LABEL / 2, y + heights[i] / 2 + 11 + (n - (lines.length - 1) / 2) * 38));
    ctx.textAlign = 'left';
    rank.films.forEach((film, n) => drawPoster(ctx, posters.get(film), film, {
      x: LABEL + GAP + (n % columns) * (width + GAP), y: y + GAP + Math.floor(n / columns) * (height + GAP), width, height,
    }));
    y += heights[i];
  });
  canvas.setAttribute('role', 'img');
  canvas.setAttribute('aria-label', `${title}. ${ranks.filter((r) => r.films.length).map((r) => `${r.name}: ${r.films.map((f) => f.title).join(', ')}.`).join(' ')}`);
  return canvas;
}

export async function shareTierlist(tierlist) {
  const modal = openModal({
    title: 'Teilen', size: 'small',
    body: html`<div class="stack"><div data-image><p class="meta-label" role="status">Das Bild entsteht …</p></div>
      <div class="form-actions"><button type="button" class="btn btn--primary" data-share disabled>Teilen</button></div></div>`,
  });
  const canvas = await drawTierlist(tierlist);
  $('[data-image]', modal.el).replaceChildren(canvas);
  readyToShare($('[data-share]', modal.el), canvas, `Tierlist ${tierlist.title}`);
}
