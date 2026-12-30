// node local.js [port] [page]
// The mailbox on this same PC, to try things out without Cloudflare. Its key is NOW_PLAYING_KEY.
import { createServer } from 'node:http';
import worker, { Box } from './worker.js';

const [port = 8783, SITE = 'http://127.0.0.1:8781'] = process.argv.slice(2);

const kept = new Map();
const storage = {
  get: async key => kept.get(key),
  put: async (key, value) => { kept.set(key, value); }
};
const box = new Box({ storage }, { SITE });
const env = { SITE, KEY: process.env.NOW_PLAYING_KEY, BOX: { idFromName: name => name, get: () => box } };

createServer(async (request, answer) => {
  const parts = [];
  for await (const part of request) parts.push(part);
  const response = await worker.fetch(new Request(`http://127.0.0.1:${port}${request.url}`, {
    method: request.method,
    headers: request.headers,
    body: parts.length ? Buffer.concat(parts) : undefined
  }), env);
  answer.writeHead(response.status, Object.fromEntries(response.headers));
  answer.end(Buffer.from(await response.arrayBuffer()));
}).listen(+port, '127.0.0.1');
