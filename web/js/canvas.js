// Gemeinsames für Bilder zum Teilen: Plakate, Text, Sterne und das Teilen-Menü.
import { toast } from '/kit/js/ui.js';

// Gleiche Form wie in /kit/js/stars.js, dort nicht als Wert verfügbar.
const STAR_PATH = 'M12 2.4l2.9 6 6.6.9-4.8 4.6 1.2 6.6L12 17.3 6.1 20.5l1.2-6.6-4.8-4.6 6.6-.9z';

export const color = (name) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();

/** null, wenn sich das Bild nicht laden lässt. */
export async function loadImage(src) {
  const img = new Image();
  img.src = src;
  try { await img.decode(); return img; } catch { return null; }
}

/** Plakat eines eigenen Eintrags, null, wenn es keins gibt. */
export const loadPoster = async (film) => (film.poster ? loadImage(`/api/diary/${film.id}/poster?${new URLSearchParams({ v: film.poster })}`) : null);

/** Zeilen, die in die Breite passen. Was nicht in max Zeilen passt, endet mit „…“. */
export function wrapText(ctx, text, width, max) {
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

/** Fünf Sterne, waagerecht mittig um x. */
export function drawStars(ctx, rating, { x, y, size, gap }) {
  const star = new Path2D(STAR_PATH);
  const left = x - (5 * size + 4 * gap) / 2;
  for (let i = 0; i < 5; i++) {
    ctx.save();
    ctx.translate(left + i * (size + gap), y);
    ctx.scale(size / 24, size / 24);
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

/** Ohne Bild steht der Anfangsbuchstabe auf der Fläche. */
export function drawPoster(ctx, img, film, { x, y, width, height }) {
  ctx.fillStyle = color('--surface');
  ctx.fillRect(x, y, width, height);
  if (img) {
    // Füllt die Fläche im Verhältnis 2:3 und schneidet Überstehendes ab.
    const scale = Math.max(width / img.naturalWidth, height / img.naturalHeight);
    const [w, h] = [width / scale, height / scale];
    ctx.drawImage(img, (img.naturalWidth - w) / 2, (img.naturalHeight - h) / 2, w, h, x, y, width, height);
    return;
  }
  ctx.save();
  ctx.textAlign = 'center';
  ctx.fillStyle = color('--ink');
  ctx.font = `${Math.round(height * 0.37)}px "Instrument Serif", serif`;
  ctx.fillText([...film.title][0], x + width / 2, y + height * 0.62);
  ctx.restore();
}

/** Freie Plätze füllt eine Bauhaus-Form, damit auch wenige Titel ein ganzes Bild ergeben. */
export function drawShape(ctx, i, { x, y, width, height }) {
  const size = Math.min(width, height);
  const [cx, cy] = [x + width / 2, y + height / 2];
  ctx.fillStyle = color(['--red', '--yellow', '--blue'][i % 3]);
  ctx.beginPath();
  if (i % 3 === 0) ctx.arc(cx, cy, size / 2, 0, 2 * Math.PI);
  else if (i % 3 === 1) ctx.rect(cx - size / 2, cy - size / 2, size, size);
  else { ctx.moveTo(cx - size / 2, cy + size / 2); ctx.arc(cx - size / 2, cy + size / 2, size, -Math.PI / 2, 0); }
  ctx.fill();
}

/** Macht aus dem fertigen Bild eine Datei und gibt frei, was beim Tippen passiert: Teilen-Menü oder Speichern. */
export function readyToShare(button, canvas, title) {
  // Vorab fertig, denn das Teilen-Menü öffnet sich nur unmittelbar nach dem Tippen.
  // Nicht mit toBlob: Chromium ruft dort manchmal nie zurück.
  const bytes = Uint8Array.from(atob(canvas.toDataURL('image/jpeg', 0.92).split(',')[1]), (c) => c.charCodeAt(0));
  const name = title.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, '-').replace(/^-|-$/g, '').slice(0, 60) || 'film';
  const file = new File([bytes], `${name}.jpg`, { type: 'image/jpeg' });
  const native = !!navigator.canShare?.({ files: [file] });
  button.textContent = native ? 'Teilen' : 'Bild speichern';
  button.disabled = false;
  button.onclick = async () => {
    if (native) {
      try { await navigator.share({ files: [file] }); } catch (err) { if (err.name !== 'AbortError') toast('Teilen hat nicht geklappt.', { kind: 'error' }); }
      return;
    }
    const link = Object.assign(document.createElement('a'), { href: URL.createObjectURL(file), download: file.name });
    link.click();
    setTimeout(() => URL.revokeObjectURL(link.href), 60_000);
  };
}
