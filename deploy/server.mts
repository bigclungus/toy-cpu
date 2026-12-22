import http from 'node:http';
import { readFile } from 'node:fs/promises';

const files: Record<string, [string, string]> = {
  '/': ['index.html', 'text/html; charset=utf-8'],
  '/app.js': ['app.js', 'text/javascript; charset=utf-8'],
  '/cpu.js': ['cpu.js', 'text/javascript; charset=utf-8'],
  '/assembler.js': ['assembler.js', 'text/javascript; charset=utf-8'],
  '/program-storage.js': ['program-storage.js', 'text/javascript; charset=utf-8'],
  '/style.css': ['style.css', 'text/css; charset=utf-8'],
  '/toy_cpu_web.wasm': ['toy_cpu_web.wasm', 'application/wasm'],
};

http.createServer(async (req, res) => {
  const path = new URL(req.url ?? '', 'http://localhost').pathname;
  if (path === '/healthz') return res.writeHead(200).end('ok');
  const file = files[path];
  if (!file || !['GET', 'HEAD'].includes(req.method ?? '')) return res.writeHead(404).end('Not found');
  try {
    const data = await readFile(new URL(`./${file[0]}`, import.meta.url));
    res.writeHead(200, { 'Content-Type': file[1], 'X-Content-Type-Options': 'nosniff', 'Cache-Control': 'no-cache' });
    res.end(req.method === 'HEAD' ? undefined : data);
  } catch {
    res.writeHead(500).end('Asset unavailable');
  }
}).listen(process.env.SOCKET_PATH);
