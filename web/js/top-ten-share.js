// Top 10 des Jahres als Bild zum Teilen: Platz 1 groß, die anderen kleiner, darunter alle Namen.
import { $, html } from '/kit/js/dom.js';
import { openModal } from '/kit/js/ui.js';
import { color, drawPoster, drawShape, loadPoster, readyToShare, wrapText } from './canvas.js';

const [WIDTH, HEIGHT, MARGIN, GAP] = [1080, 1920, 80, 20]; // Hochformat wie ein Handy
const INNER = WIDTH - 2 * MARGIN;
const TOP = 340;
const BIG = 670; // Höhe von Platz 1. Daneben passen genau vier kleine Plakate.
const NAMES = { film: 'Filme', serie: 'Serien' };
const LIST = { y: 1376, row: 96 };

const sans = (size) => `600 ${size}px "Instrument Sans", sans-serif`;
const serif = (size) => `${size}px "Instrument Serif", serif`;

/** Zehn Plätze: 1 groß links, 2 bis 5 daneben, 6 bis 10 in einer Reihe darunter. */
function places() {
  const [height, small] = [BIG, (BIG - GAP) / 2];
  const [width, narrow] = [(height * 2) / 3, (small * 2) / 3];
  const left = MARGIN + width + GAP;
  const row = (INNER - 4 * GAP) / 5;
  return [
    { x: MARGIN, y: TOP, width, height },
    ...[0, 1, 2, 3].map((i) => ({ x: left + (i % 2) * (narrow + GAP), y: TOP + Math.floor(i / 2) * (small + GAP), width: narrow, height: small })),
    ...[0, 1, 2, 3, 4].map((i) => ({ x: MARGIN + i * (row + GAP), y: TOP + height + GAP, width: row, height: row * 1.5 })),
  ];
}

async function drawTopTen(films, kind, year) {
  const canvas = Object.assign(document.createElement('canvas'), { width: WIDTH, height: HEIGHT, className: 'share-image' });
  const ctx = canvas.getContext('2d');
  const letters = films.map((f) => f.title).join('');
  const [posters] = await Promise.all([Promise.all(films.map(loadPoster)), document.fonts.load(serif(156), letters), document.fonts.load(sans(44), letters)]);
  ctx.fillStyle = color('--paper');
  ctx.fillRect(0, 0, WIDTH, HEIGHT);
  ctx.fillStyle = color('--ink');
  ctx.font = sans(44);
  ctx.fillText('Meine Top 10', MARGIN, 126);
  ctx.font = serif(156);
  ctx.fillText(`${NAMES[kind]} ${year}`, MARGIN - 6, 270);

  places().forEach((place, i) => {
    if (!films[i]) { drawShape(ctx, i, place); return; }
    drawPoster(ctx, posters[i], films[i], place);
    const size = i ? 52 : 96;
    ctx.fillStyle = color('--ink');
    ctx.fillRect(place.x, place.y, size, size);
    ctx.save();
    ctx.textAlign = 'center';
    ctx.fillStyle = color('--paper');
    ctx.font = sans(size * 0.6);
    ctx.fillText(i + 1, place.x + size / 2, place.y + size * 0.71);
    ctx.restore();
  });

  const column = (INNER - 2 * GAP) / 2;
  films.forEach((film, i) => {
    const [x, y] = [MARGIN + Math.floor(i / 5) * (column + 2 * GAP), LIST.y + (i % 5) * LIST.row];
    ctx.fillStyle = color('--muted');
    ctx.font = sans(34);
    ctx.fillText(i + 1, x, y);
    ctx.fillStyle = color('--ink');
    const lines = wrapText(ctx, film.title, column - 60, 2);
    lines.forEach((line, n) => ctx.fillText(line, x + 60, y + n * 40));
  });
  canvas.setAttribute('role', 'img');
  canvas.setAttribute('aria-label', `Meine Top 10 ${NAMES[kind]} ${year}: ${films.map((f) => f.title).join(', ')}.`);
  return canvas;
}

export async function shareTopTen(films, kind, year) {
  const modal = openModal({
    title: 'Teilen', size: 'small',
    body: html`<div class="stack"><div data-image></div><div class="form-actions"><button type="button" class="btn btn--primary" data-share disabled>Teilen</button></div></div>`,
  });
  const canvas = await drawTopTen(films, kind, year);
  $('[data-image]', modal.el).replaceChildren(canvas);
  readyToShare($('[data-share]', modal.el), canvas, `Top 10 ${NAMES[kind]} ${year}`);
}
