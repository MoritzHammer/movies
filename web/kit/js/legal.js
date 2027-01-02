// Impressum und Datenschutz in den Einstellungen. Die Seiten selbst liefert der Server (legal.rs), ohne Anmeldung.
import { api } from './api.js';
import { html, render } from './dom.js';

const NAMES = { LEGAL_NAME: 'Name', LEGAL_ADDRESS: 'Anschrift', LEGAL_EMAIL: 'E-Mail-Adresse', LEGAL_LOG_DAYS: 'wie lange der Proxy Protokolle behält' };

/** Hilfe, vor der Version. Der Admin sieht zusätzlich, was auf den Seiten fehlt. Am Server: legal.routes(). */
export const legalBlock = ({ base = '/ext' } = {}) => ({
  id: 'sec-rechtliches', title: 'Rechtliches',
  render: async (host, { me, signal }) => {
    const missing = me.is_admin ? (await api.get('/api/legal', { signal })).missing : [];
    render(host, html`<div class="stack">
      ${missing.length ? html`<p class="body-copy" data-missing>Auf den Seiten fehlt noch: ${missing.map((m) => `${NAMES[m] ?? m} (${m})`).join(', ')}. Trag es am Server in der .env ein.</p>` : ''}
      <div class="row"><a class="btn" href="${base}/impressum">Impressum</a><a class="btn" href="${base}/datenschutz">Datenschutz</a></div></div>`);
  },
});
