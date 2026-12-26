// Nachgebautes ntfy für Tests und zum Ausprobieren. Aufruf: node tests/e2e/fake-ntfy.mjs 4195
// GET /sent nennt alle Nachrichten. Das Thema „verboten“ wird abgelehnt.
import { createServer } from 'node:http';

const sent = [];
createServer(async (req, res) => {
  const send = (status, body) => { res.writeHead(status, { 'Content-Type': 'application/json' }); res.end(JSON.stringify(body)); };
  if (req.method === 'GET') return send(200, req.url === '/sent' ? sent : {});
  const parts = [];
  for await (const part of req) parts.push(part);
  const message = JSON.parse(Buffer.concat(parts));
  if (message.topic === 'verboten') return send(403, { error: 'forbidden' });
  sent.push(message);
  return send(200, {});
}).listen(Number(process.argv[2]), '127.0.0.1');
