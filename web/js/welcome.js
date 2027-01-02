// Die erste Frage an jeden neuen Nutzer: Welche Dienste hast du? Ohne Antwort geht es nicht weiter, „keinen davon“ ist eine.
// Gemerkt wird sie im Stand der Einrichtung aus dem Kit (PUT /api/me/progress), also für alle Geräte.
// Die Einrichtung des Kits selbst passt hier nicht: Dort darf kein Schritt Pflicht sein.
import { api } from '/kit/js/api.js';
import { $, html } from '/kit/js/dom.js';
import { whenUnlocked } from '/kit/js/lock.js';
import { openModal, toast } from '/kit/js/ui.js';
import { mountPicker, saveServices } from './streaming.js';

const answered = () => api.put('/api/me/progress', { setup: 'fertig' });

/** Ergebnis true: Es gibt eine neue Auswahl. Antwortet der Server oder TMDB nicht, kommt die Frage beim nächsten Öffnen. */
export async function askServices() {
  const all = await api.get('/api/streaming/services').catch(() => []);
  if (!all.length) return false;
  // Wer schon gewählt hat, hat die Frage beantwortet.
  if (all.some((s) => s.chosen)) { await answered().catch(() => {}); return false; }
  await whenUnlocked();

  const modal = openModal({
    title: 'Welche Dienste hast du?',
    body: html`
      <p class="body-copy welcome-intro" tabindex="-1" data-intro>Tippe alles an, was du hast. Movies zeigt dir dann bei jedem Titel, ob er dort läuft.</p>
      <div data-picker></div>
      <p class="hint">Ändern kannst du das jederzeit in den Einstellungen unter „Meine Dienste“.</p>
      <div class="form-actions modal-actions"><button type="button" class="btn" data-close hidden>Später</button><button type="button" class="btn btn--primary" data-done></button></div>`,
    focus: '[data-intro]',
  });
  const later = $('.form-actions [data-close]', modal.el);
  const done = $('[data-done]', modal.el);
  $('.modal-head [data-close]', modal.el).remove();
  // Weder Escape noch ein Tipp daneben schließt die Frage.
  const hold = (e) => {
    if (!modal.el.isConnected) { for (const type of ['click', 'keydown']) removeEventListener(type, hold, true); return; }
    if (e.type === 'click' ? e.target === modal.el : e.key === 'Escape' && modal.el.contains(e.target)) e.stopPropagation();
  };
  for (const type of ['click', 'keydown']) addEventListener(type, hold, true);

  const label = () => { done.textContent = all.some((s) => s.chosen) ? 'Fertig' : 'Ich habe keinen davon'; };
  mountPicker($('[data-picker]', modal.el), all, { name: 'welcome-search', onToggle: label });
  label();
  done.addEventListener('click', async () => {
    done.disabled = true;
    try {
      await saveServices(all);
      await answered();
      modal.close(true);
    } catch (err) {
      // Ohne Verbindung darf die Frage niemanden aussperren.
      done.disabled = false;
      later.hidden = false;
      toast(err.message, { kind: 'error' });
    }
  });
  return (await modal.done) === true && all.some((s) => s.chosen);
}
