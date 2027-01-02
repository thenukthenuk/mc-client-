'use strict';
// Zero-dependency static content server for Solace Client.
// Serves ./public, rebuilds the legal pages when content/ or site.json change.
const http = require('http');
const fs = require('fs');
const path = require('path');
const zlib = require('zlib');
const { build } = require('./build');
const { createCurseForgeProxy } = require('./curseforge-proxy');
const { createApi } = require('./api');
const firebase = require('./firebase');
const { createSite } = require('./site');
const { backgroundManifest } = require('./backgrounds');
require('./env').loadEnv(require('path').join(__dirname, '.env'));

const SEC = {
  'X-Content-Type-Options': 'nosniff',
  'X-Frame-Options': 'DENY',
  'Referrer-Policy': 'no-referrer',
  'Cross-Origin-Resource-Policy': 'cross-origin',
  'Permissions-Policy': 'geolocation=(), camera=(), microphone=()',
  'Strict-Transport-Security': 'max-age=31536000; includeSubDomains',
  'Content-Security-Policy': "default-src 'none'; style-src 'unsafe-inline'; img-src 'self' data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
};

const PUBLIC = fs.realpathSync(path.join(__dirname, 'public'));
const PORT = Number(process.env.SERVER_PORT || process.env.PORT || 3000);
const HOST = process.env.HOST || '0.0.0.0';
const curseforge = createCurseForgeProxy({ apiKey: process.env.CURSEFORGE_API_KEY });
const serviceAccountFile = path.resolve(__dirname, process.env.FIREBASE_SERVICE_ACCOUNT || 'serviceAccount.json');
const databaseURL = process.env.FIREBASE_DATABASE_URL || 'https://solace-client-default-rtdb.asia-southeast1.firebasedatabase.app';
let store = null;
try {
  store = firebase.database({ serviceAccountFile, databaseURL });
} catch (error) {
  console.warn(`Firebase database off: cannot read ${serviceAccountFile}`);
}
if (!process.env.FIREBASE_WEB_API_KEY) console.warn('Sign-up off: set FIREBASE_WEB_API_KEY in .env');
const site = createSite({
  cosmeticsDir: path.join(__dirname, 'public', 'solace', 'cosmetics'),
  dataDir: path.join(__dirname, 'data'),
  adminKey: process.env.ADMIN_API_KEY,
  signingKeyFile: path.join(__dirname, 'update-key.pem'),
});
const api = createApi({
  store,
  auth: process.env.FIREBASE_WEB_API_KEY ? firebase.auth({ apiKey: process.env.FIREBASE_WEB_API_KEY }) : null,
  cosmeticsDir: path.join(__dirname, 'public', 'solace', 'cosmetics'),
  adminKey: process.env.ADMIN_API_KEY,
  storeUrl: process.env.STORE_URL,
});
api.prune();
setInterval(() => api.prune(), 60_000).unref();
const TRUST_PROXY = ['1', 'true', 'yes'].includes(String(process.env.TRUST_PROXY || '').toLowerCase());

const TYPES = {
  '.json': 'application/json; charset=utf-8',
  '.html': 'text/html; charset=utf-8',
  '.md': 'text/markdown; charset=utf-8',
  '.txt': 'text/plain; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.jpeg': 'image/jpeg',
  '.webp': 'image/webp',
  '.mrpack': 'application/octet-stream',
  '.jar': 'application/java-archive',
  '.zip': 'application/zip',
};
const COMPRESSIBLE = new Set(['.json', '.html', '.md', '.txt', '.svg']);
const REWRITES = { '/': '/index.html', '/legal/terms': '/legal/terms.html', '/legal/privacy': '/legal/privacy.html' };

// Fixed-window rate limit per client, memory only. Fails open if the table gets huge.
const RATE_LIMIT = 300; // requests per minute per client
const hits = new Map();
const configuredProxyLimit = Number(process.env.CURSEFORGE_PROXY_RATE_LIMIT || 60);
const PROXY_RATE_LIMIT = Number.isInteger(configuredProxyLimit) && configuredProxyLimit > 0
  ? configuredProxyLimit : 60;
const proxyHits = new Map();
setInterval(() => {
  hits.clear();
  proxyHits.clear();
}, 60_000).unref();
function countHit(table, ip, limit) {
  if (table.size > 50_000) return false;
  const n = (table.get(ip) || 0) + 1;
  table.set(ip, n);
  return n > limit;
}
function limited(ip) {
  return countHit(hits, ip, RATE_LIMIT);
}
function proxyLimited(ip) {
  return countHit(proxyHits, ip, PROXY_RATE_LIMIT);
}
function clientIp(req) {
  if (TRUST_PROXY) {
    const forwarded = req.headers['cf-connecting-ip'];
    if (typeof forwarded === 'string' && forwarded.trim()) return forwarded.trim().slice(0, 64);
  }
  return req.socket.remoteAddress || 'unknown';
}

function send(res, code, body, headers = {}) {
  res.writeHead(code, { ...SEC, 'Access-Control-Allow-Origin': '*', ...headers });
  res.end(body);
}
const json = (res, code, obj) => send(res, code, JSON.stringify(obj), { 'Content-Type': TYPES['.json'], 'Cache-Control': 'no-store' });

function locate(urlPath) {
  let p;
  try { p = decodeURIComponent(urlPath); } catch { return null; }
  if (p.includes('\0') || p.split('/').some((s) => s.startsWith('.'))) return null;
  p = REWRITES[p] || p;
  const full = path.normalize(path.join(PUBLIC, p));
  if (full !== PUBLIC && !full.startsWith(PUBLIC + path.sep)) return null;
  try {
    const real = fs.realpathSync(full); // blocks symlinks that point outside public/
    if (!real.startsWith(PUBLIC + path.sep)) return null;
    const st = fs.statSync(real);
    return st.isFile() ? { file: real, st } : null;
  } catch { return null; }
}

const server = http.createServer((req, res) => {
  const started = Date.now();
  const urlPath = (req.url || '/').split('?')[0];
  res.on('finish', () => console.log(`${new Date().toISOString()} ${req.method} ${urlPath} ${res.statusCode} ${Date.now() - started}ms`));

  const isProxyRequest = curseforge.owns(req.url);
  const isSiteRequest = site.owns(req.url);
  const isApiRequest = isSiteRequest || api.owns(req.url);
  if (!isProxyRequest && !isApiRequest && req.method !== 'GET' && req.method !== 'HEAD') return json(res, 405, { error: 'method not allowed' });
  if (urlPath === '/health') return send(res, 200, 'ok', { 'Content-Type': TYPES['.txt'], 'Cache-Control': 'no-store' });

  const ip = clientIp(req);
  if (isProxyRequest && proxyLimited(ip)) return json(res, 429, { error: 'too many requests' });
  if (limited(ip)) return json(res, 429, { error: 'too many requests' });

  if (isSiteRequest) return site.handle(req, res);
  if (isApiRequest) return api.handle(req, res, json);

  if (isProxyRequest) {
    curseforge.handle(req, res).catch(() => {
      if (!res.headersSent) json(res, 500, { error: 'proxy_error' });
      else res.destroy();
    });
    return;
  }

  if (urlPath === '/api/backgrounds' && req.method === 'GET') {
    const manifest = backgroundManifest(
      path.join(PUBLIC, 'images'),
      process.env.BACKGROUND_INTERVAL_SECONDS,
    );
    return send(res, 200, JSON.stringify(manifest), {
      'Content-Type': TYPES['.json'],
      'Cache-Control': 'no-store',
    });
  }

  const hit = locate(urlPath);
  if (!hit) return json(res, 404, { error: 'not found' });

  const ext = path.extname(hit.file).toLowerCase();
  const etag = `W/"${hit.st.size.toString(16)}-${Math.floor(hit.st.mtimeMs).toString(16)}"`;
  const headers = {
    'Content-Type': TYPES[ext] || 'application/octet-stream',
    ETag: etag,
    'Last-Modified': hit.st.mtime.toUTCString(),
    'Cache-Control': ext === '.json' ? 'public, max-age=300' : 'public, max-age=3600',
  };
  if (req.headers['if-none-match'] === etag) return send(res, 304, '', headers);

  const gzip = COMPRESSIBLE.has(ext) && /\bgzip\b/.test(req.headers['accept-encoding'] || '') && hit.st.size < 5_000_000;
  if (gzip) { headers.Vary = 'Accept-Encoding'; headers['Content-Encoding'] = 'gzip'; }
  if (req.method === 'HEAD') return send(res, 200, '', headers);

  if (gzip) return send(res, 200, zlib.gzipSync(fs.readFileSync(hit.file)), headers);
  headers['Content-Length'] = hit.st.size;
  res.writeHead(200, { ...SEC, 'Access-Control-Allow-Origin': '*', ...headers });
  fs.createReadStream(hit.file).on('error', () => res.destroy()).pipe(res);
});

function rebuild() { try { build(); } catch (err) { console.error('build failed:', err.message); } }
rebuild();
for (const f of ['site.json', 'content/terms.md', 'content/privacy.md']) {
  fs.watchFile(path.join(__dirname, f), { interval: 3000 }, rebuild);
}

// Client builds are large, so allow slow uploads
server.requestTimeout = 30 * 60_000;
server.listen(PORT, HOST, () => {
  console.log(`Solace server listening on ${HOST}:${PORT}`);
  if (!curseforge.configured) console.warn('CurseForge proxy not configured: set CURSEFORGE_API_KEY on the server.');
});
for (const sig of ['SIGTERM', 'SIGINT']) process.on(sig, () => server.close(() => process.exit(0)));
