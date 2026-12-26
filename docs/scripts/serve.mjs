import { createServer } from 'node:http';
import { stat, readFile } from 'node:fs/promises';
import { extname, resolve, sep } from 'node:path';

const root = resolve('out');
const basePath = '/cli';
const port = Number(process.env.PORT || 3000);
const host = process.env.HOST || '127.0.0.1';
const types = {
  '.css': 'text/css; charset=utf-8',
  '.html': 'text/html; charset=utf-8',
  '.ico': 'image/x-icon',
  '.js': 'text/javascript; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.png': 'image/png',
  '.svg': 'image/svg+xml',
  '.txt': 'text/plain; charset=utf-8',
  '.woff': 'font/woff',
  '.woff2': 'font/woff2',
  '.xml': 'application/xml; charset=utf-8',
};

async function file(path) {
  try {
    return (await stat(path)).isFile() ? path : null;
  } catch {
    return null;
  }
}

async function resolveRequest(pathname) {
  const base = resolve(root, `.${pathname}`);
  if (base !== root && !base.startsWith(`${root}${sep}`)) return null;
  const candidates = pathname.endsWith('/')
    ? [resolve(base, 'index.html')]
    : [`${base}.html`, resolve(base, 'index.html'), base];
  for (const candidate of candidates) {
    const found = await file(candidate);
    if (found) return found;
  }
  return null;
}

createServer(async (request, response) => {
  try {
    let pathname = decodeURIComponent(new URL(request.url, 'http://localhost').pathname);
    if (pathname === basePath) pathname = '/';
    else if (pathname.startsWith(`${basePath}/`)) pathname = pathname.slice(basePath.length);
    const path = await resolveRequest(pathname);
    if (!path) {
      response.writeHead(404, { 'Content-Type': 'text/plain; charset=utf-8' });
      response.end('Not found');
      return;
    }
    const body = await readFile(path);
    response.writeHead(200, {
      'Content-Type': pathname.startsWith('/api/search')
        ? 'application/json; charset=utf-8'
        : types[extname(path)] || 'application/octet-stream',
      'Cache-Control': 'no-cache',
    });
    response.end(body);
  } catch {
    response.writeHead(400, { 'Content-Type': 'text/plain; charset=utf-8' });
    response.end('Bad request');
  }
}).listen(port, host, () => {
  console.log(`Ferriscope docs available at http://${host}:${port}`);
});
