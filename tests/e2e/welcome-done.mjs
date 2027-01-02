import { request } from '@playwright/test';

/** Die erste Frage nach den Diensten ist in den Tests beantwortet, sonst läge sie über jeder Seite. Sie selbst prüft willkommen.spec.mjs. */
export default async function answerWelcome() {
  const answer = async (port, headers = {}) => {
    const user = await request.newContext({ baseURL: `http://127.0.0.1:${port}`, extraHTTPHeaders: headers });
    const res = await user.put('/api/me/progress', { data: { setup: 'fertig' } });
    if (!res.ok()) throw new Error(`Erste Frage nicht beantwortet: ${res.status()}`);
    await user.dispose();
  };
  await answer(process.env.TEST_PORT || '4190');
  for (const name of ['Moritz', 'Anna', 'Ben']) await answer(process.env.TEST_GROUPS_PORT || '4197', { 'remote-user': name.toLowerCase(), 'remote-name': name });
}
