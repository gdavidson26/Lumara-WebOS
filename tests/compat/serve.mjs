// Minimal static file server for the TV bundle (no dependencies).
//
// Usage: node tests/compat/serve.mjs [dir] [port] [host]
// Defaults: target/lumara-tv/dist on port 8790, bound to 127.0.0.1.
// Pass host 0.0.0.0 to open the build in a TV's own web browser on your home
// network (same engine as the TV's apps): http://<this-pc-ip>:8790
// Serves files only from `dir`; requests that try to escape it ("..") get a 403.
import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { extname, join, normalize, resolve } from 'node:path';

const root = resolve(process.argv[2] || 'target/lumara-tv/dist');
const port = Number(process.argv[3] || 8790);
const host = process.argv[4] || '127.0.0.1';
const types = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.wasm': 'application/wasm',
  '.css': 'text/css; charset=utf-8',
  '.png': 'image/png',
  '.svg': 'image/svg+xml',
};

createServer(async (req, res) => {
  const path = decodeURIComponent((req.url || '/').split('?')[0]);
  const file = normalize(join(root, path === '/' ? 'index.html' : path));
  if (!file.startsWith(root)) {
    res.writeHead(403).end();
    return;
  }
  try {
    const body = await readFile(file);
    res.writeHead(200, { 'content-type': types[extname(file)] || 'application/octet-stream', 'cache-control': 'no-store' });
    res.end(body);
  } catch {
    res.writeHead(404).end();
  }
}).listen(port, host, () => {
  console.log(`serving ${root} on http://${host}:${port}`);
});
