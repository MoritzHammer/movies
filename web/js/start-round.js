// „Finde Film“ und „Finde Serie“: dieselben zwei Knöpfe bei Entdecken, in einer Gruppe und mit einem Gast.
import { api } from '/kit/js/api.js';
import { toast } from '/kit/js/ui.js';

/** where ist { group_id }, { guest: true } oder leer für die Suche allein. */
export function mountFind(root, where) {
  for (const btn of root.querySelectorAll('[data-find]')) {
    btn.addEventListener('click', async () => {
      btn.disabled = true;
      try {
        const { id } = await api.post('/api/rounds', { ...where, kind: btn.dataset.find });
        location.hash = `#/finden/${id}`;
      } catch (err) {
        btn.disabled = false;
        toast(err.message, { kind: 'error' });
      }
    });
  }
}
