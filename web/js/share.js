// „Teilen“: malt Plakat, Titel, Sterne und Notiz in ein Bild. Es verlässt das Gerät nur über das Teilen-Menü.
import { $, html } from '/kit/js/dom.js';
import { openModal } from '/kit/js/ui.js';
import { color, drawPoster, drawStars, loadPoster, readyToShare, wrapText } from './canvas.js';

const [WIDTH, HEIGHT, MARGIN] = [1080, 1350, 80];
const POSTER = { height: 870, y: 80 };
const STAR = { size: 84, gap: 12, y: 1206 };
// Mit Notiz wird das Plakat kleiner und alles darunter rückt so weit nach oben.
const NOTE = { space: 190, lines: 3, height: 50 };

async function drawCard(canvas, film) {
  canvas.width = WIDTH;
  canvas.height = HEIGHT;
  const ctx = canvas.getContext('2d');
  const [img] = await Promise.all([loadPoster(film), document.fonts.load('88px "Instrument Serif"', film.title), document.fonts.load('600 36px "Instrument Sans"'), document.fonts.load('italic 42px "Instrument Serif"')]);
  const up = film.note ? NOTE.space : 0;
  const height = POSTER.height - up;
  const width = height * 2 / 3;
  const x = (WIDTH - width) / 2;
  ctx.fillStyle = color('--paper');
  ctx.fillRect(0, 0, WIDTH, HEIGHT);
  // Bauhaus: Kreis und Viertel hinter dem Plakat.
  ctx.fillStyle = color('--red');
  ctx.beginPath(); ctx.arc(x, 330, 190, 0, 2 * Math.PI); ctx.fill();
  ctx.fillStyle = color('--blue');
  ctx.fillRect(x + width - 150, 640 - up, 300, 300);

  ctx.textAlign = 'center';
  drawPoster(ctx, img, film, { x, y: POSTER.y, width, height });
  ctx.fillStyle = color('--ink');
  ctx.font = '76px "Instrument Serif", serif';
  const lines = wrapText(ctx, film.title, WIDTH - 2 * MARGIN, 2);
  // Ohne Sterne ist unten mehr Platz, dann rückt der Text etwas tiefer.
  let y = (lines.length > 1 ? 1030 : 1064) - up + (film.rating || up ? 0 : 50);
  for (const line of lines) { ctx.fillText(line, WIDTH / 2, y); y += 72; }
  ctx.fillStyle = color('--muted');
  ctx.font = '600 36px "Instrument Sans", sans-serif';
  ctx.fillText([film.season && `Staffel ${film.season}`, film.year].filter(Boolean).join(' · '), WIDTH / 2, y - 14);
  if (film.rating) drawStars(ctx, film.rating, { x: WIDTH / 2, y: STAR.y - up, size: STAR.size, gap: STAR.gap });
  if (film.note) {
    ctx.fillStyle = color('--ink');
    ctx.font = 'italic 42px "Instrument Serif", serif';
    let line = film.rating ? 1168 : 1080;
    for (const text of wrapText(ctx, film.note, WIDTH - 2 * MARGIN, NOTE.lines)) { ctx.fillText(text, WIDTH / 2, line); line += NOTE.height; }
  }
}

/** film ist ein eigener Eintrag mit id. */
export async function openShare(film) {
  const modal = openModal({
    title: 'Teilen', size: 'small',
    body: html`<canvas class="share-image" role="img" aria-label="Bild mit Plakat, Titel, Sternen und Notiz"></canvas>
      <div class="form-actions"><button type="button" class="btn btn--primary" data-share disabled>Teilen</button></div>`,
  });
  const button = $('[data-share]', modal.el);
  const canvas = $('canvas', modal.el);
  await drawCard(canvas, film);
  readyToShare(button, canvas, film.title);
}
