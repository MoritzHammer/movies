// „Teilen“: malt Plakat, Titel, Sterne und Notiz in ein Bild. Es verlässt das Gerät nur über das Teilen-Menü.
import { $, html } from '/kit/js/dom.js';
import { openModal, toast } from '/kit/js/ui.js';

const [WIDTH, HEIGHT, MARGIN] = [1080, 1350, 80];
const POSTER = { height: 870, y: 80 };
const STAR = { size: 84, gap: 12, y: 1206 };
// Mit Notiz wird das Plakat kleiner und alles darunter rückt so weit nach oben.
const NOTE = { space: 190, lines: 3, height: 50 };
// Gleiche Form wie in /kit/js/stars.js, dort nicht als Wert verfügbar.
const STAR_PATH = 'M12 2.4l2.9 6 6.6.9-4.8 4.6 1.2 6.6L12 17.3 6.1 20.5l1.2-6.6-4.8-4.6 6.6-.9z';

const color = (name) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();

/** null, wenn es kein Plakat gibt oder es sich nicht laden lässt. */
async function loadPoster(film) {
  if (!film.poster) return null;
  const img = new Image();
  img.src = `/api/diary/${film.id}/poster?${new URLSearchParams({ v: film.poster })}`;
  try { await img.decode(); return img; } catch { return null; }
}

/** Zeilen, die in die Breite passen. Was nicht in max Zeilen passt, endet mit „…“. */
function wrapText(ctx, text, width, max) {
  const lines = [''];
  for (const word of text.split(/\s+/)) {
    const next = `${lines.at(-1)} ${word}`.trim();
    if (lines.at(-1) && ctx.measureText(next).width > width) lines.push(word); else lines[lines.length - 1] = next;
  }
  const out = lines.slice(0, max);
  if (lines.length > max) out[max - 1] += ' …';
  return out.map((line) => {
    let short = line;
    while (short.length > 1 && ctx.measureText(short).width > width) short = `${short.replace(/ ?…$/, '').slice(0, -1)}…`;
    return short;
  });
}

function drawStars(ctx, rating, y) {
  const star = new Path2D(STAR_PATH);
  const left = (WIDTH - 5 * STAR.size - 4 * STAR.gap) / 2;
  for (let i = 0; i < 5; i++) {
    ctx.save();
    ctx.translate(left + i * (STAR.size + STAR.gap), y);
    ctx.scale(STAR.size / 24, STAR.size / 24);
    ctx.save();
    ctx.beginPath();
    ctx.rect(0, 0, Math.min(Math.max(rating - i * 2, 0), 2) * 12, 24);
    ctx.clip();
    ctx.fillStyle = color('--yellow');
    ctx.fill(star);
    ctx.restore();
    ctx.strokeStyle = color('--ink');
    ctx.lineWidth = 1.2;
    ctx.lineJoin = 'round';
    ctx.stroke(star);
    ctx.restore();
  }
}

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
  ctx.fillStyle = color('--surface');
  ctx.fillRect(x, POSTER.y, width, height);
  if (img) {
    // Füllt die Fläche im Verhältnis 2:3 und schneidet Überstehendes ab.
    const scale = Math.max(width / img.naturalWidth, height / img.naturalHeight);
    const [w, h] = [width / scale, height / scale];
    ctx.drawImage(img, (img.naturalWidth - w) / 2, (img.naturalHeight - h) / 2, w, h, x, POSTER.y, width, height);
  } else {
    ctx.fillStyle = color('--ink');
    ctx.font = '320px "Instrument Serif", serif';
    ctx.fillText([...film.title][0], WIDTH / 2, POSTER.y + height / 2 + 105);
  }

  ctx.fillStyle = color('--ink');
  ctx.font = '76px "Instrument Serif", serif';
  const lines = wrapText(ctx, film.title, WIDTH - 2 * MARGIN, 2);
  // Ohne Sterne ist unten mehr Platz, dann rückt der Text etwas tiefer.
  let y = (lines.length > 1 ? 1030 : 1064) - up + (film.rating || up ? 0 : 50);
  for (const line of lines) { ctx.fillText(line, WIDTH / 2, y); y += 72; }
  ctx.fillStyle = color('--muted');
  ctx.font = '600 36px "Instrument Sans", sans-serif';
  ctx.fillText([film.season && `Staffel ${film.season}`, film.year].filter(Boolean).join(' · '), WIDTH / 2, y - 14);
  if (film.rating) drawStars(ctx, film.rating, STAR.y - up);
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
  // Vorab fertig, denn das Teilen-Menü öffnet sich nur unmittelbar nach dem Tippen.
  // Nicht mit toBlob: Chromium ruft dort manchmal nie zurück.
  const bytes = Uint8Array.from(atob(canvas.toDataURL('image/jpeg', 0.92).split(',')[1]), (c) => c.charCodeAt(0));
  const name = film.title.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, '-').replace(/^-|-$/g, '').slice(0, 60) || 'film';
  const file = new File([bytes], `${name}.jpg`, { type: 'image/jpeg' });
  const native = !!navigator.canShare?.({ files: [file] });
  button.textContent = native ? 'Teilen' : 'Bild speichern';
  button.disabled = false;
  button.addEventListener('click', async () => {
    if (native) {
      try { await navigator.share({ files: [file] }); } catch (err) { if (err.name !== 'AbortError') toast('Teilen hat nicht geklappt.', { kind: 'error' }); }
      return;
    }
    const link = Object.assign(document.createElement('a'), { href: URL.createObjectURL(file), download: file.name });
    link.click();
    setTimeout(() => URL.revokeObjectURL(link.href), 60_000);
  });
}
