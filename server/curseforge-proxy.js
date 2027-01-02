'use strict';

// Server-side CurseForge API proxy. The credential is read from the server
// environment and is never returned to, or accepted from, a client.
const API_PREFIX = '/api/curseforge';
const API_PATH = /^\/v1\/(?:mods|fingerprints|categories)(?:\/[A-Za-z0-9_-]+)*$/;
const MAX_BODY_BYTES = 128 * 1024;
const MAX_TARGET_LENGTH = 8192;
const DEFAULT_UPSTREAM = 'https://api.curseforge.com';
const DEFAULT_TIMEOUT_MS = 20_000;

function responseHeaders(contentType, length) {
  return {
    'Content-Type': contentType,
    'Content-Length': String(length),
    'Cache-Control': 'no-store',
    'X-Content-Type-Options': 'nosniff',
    'Referrer-Policy': 'no-referrer',
  };
}

function sendJson(res, status, payload, extraHeaders = {}) {
  const body = Buffer.from(JSON.stringify(payload));
  res.writeHead(status, { ...responseHeaders('application/json; charset=utf-8', body.length), ...extraHeaders });
  res.end(body);
}

class RequestTooLarge extends Error {}

async function readBody(req) {
  const chunks = [];
  let bytes = 0;
  for await (const chunk of req) {
    bytes += chunk.length;
    if (bytes > MAX_BODY_BYTES) throw new RequestTooLarge();
    chunks.push(chunk);
  }
  return Buffer.concat(chunks);
}

/**
 * Translate a request path under /api/curseforge to a fixed-upstream API path.
 * The query string is preserved because search/filter parameters live there.
 */
function upstreamTarget(rawUrl) {
  const value = String(rawUrl || '');
  const queryAt = value.indexOf('?');
  const pathname = queryAt === -1 ? value : value.slice(0, queryAt);
  const upstreamPath = pathname.slice(API_PREFIX.length);
  if (value.length > MAX_TARGET_LENGTH || !API_PATH.test(upstreamPath)) return null;
  return upstreamPath + (queryAt === -1 ? '' : value.slice(queryAt));
}

/**
 * @param {object} options
 * @param {string} [options.apiKey] Server-owned CurseForge credential
 * @param {string} [options.origin] Fixed upstream origin (injectable for tests)
 * @param {typeof fetch} [options.fetchImpl] Fetch implementation (injectable for tests)
 * @param {number} [options.timeoutMs]
 * @param {{warn: Function}} [options.logger]
 */
function createCurseForgeProxy(options = {}) {
  const apiKey = String(options.apiKey || '').trim();
  const upstream = new URL(options.origin || DEFAULT_UPSTREAM);
  if (upstream.protocol !== 'https:' && upstream.protocol !== 'http:') {
    throw new Error('CurseForge proxy origin must use http(s)');
  }
  const fetchImpl = options.fetchImpl || globalThis.fetch;
  if (typeof fetchImpl !== 'function') throw new Error('CurseForge proxy requires fetch');
  const timeoutMs = options.timeoutMs || DEFAULT_TIMEOUT_MS;
  const logger = options.logger || console;

  function owns(rawUrl) {
    const pathname = String(rawUrl || '').split('?')[0];
    return pathname === API_PREFIX || pathname.startsWith(`${API_PREFIX}/`);
  }

  async function handle(req, res, rawUrl = req.url) {
    try {
      const method = req.method || '';
      if (method !== 'GET' && method !== 'POST') {
        return sendJson(res, 405, { error: 'method_not_allowed' }, { Allow: 'GET, POST' });
      }
      if (!apiKey) {
        return sendJson(res, 503, { error: 'curseforge_not_configured' });
      }
      const target = upstreamTarget(rawUrl);
      if (!target) return sendJson(res, 404, { error: 'not_found' });

      let body;
      const headers = {
        Accept: 'application/json',
        'User-Agent': 'SolaceClient-Content-Proxy/1.0',
        'x-api-key': apiKey,
      };
      if (method === 'POST') {
        const contentType = String(req.headers['content-type'] || '').toLowerCase();
        if (!contentType.startsWith('application/json')) {
          return sendJson(res, 415, { error: 'json_body_required' });
        }
        try {
          body = await readBody(req);
        } catch (err) {
          if (err instanceof RequestTooLarge) {
            return sendJson(res, 413, { error: 'request_too_large' });
          }
          throw err;
        }
        // Do not forward an empty body: JSON endpoints such as /mods and
        // /fingerprints return validation responses unless given an object.
        if (body.length === 0) return sendJson(res, 400, { error: 'json_body_required' });
        headers['Content-Type'] = 'application/json';
      }

      const destination = new URL(target, upstream);
      if (destination.origin !== upstream.origin) return sendJson(res, 404, { error: 'not_found' });
      let upstreamResponse;
      try {
        upstreamResponse = await fetchImpl(destination, {
          method,
          headers,
          body,
          redirect: 'error',
          signal: AbortSignal.timeout(timeoutMs),
        });
      } catch (err) {
        logger.warn(`CurseForge proxy upstream failure: ${err && err.name ? err.name : 'request failed'}`);
        const timeout = err && (err.name === 'TimeoutError' || err.name === 'AbortError');
        return sendJson(res, timeout ? 504 : 502, { error: timeout ? 'upstream_timeout' : 'upstream_unavailable' });
      }

      const upstreamType = String(upstreamResponse.headers.get('content-type') || '').toLowerCase();
      const contentType = upstreamType.startsWith('application/json')
        ? 'application/json; charset=utf-8'
        : 'text/plain; charset=utf-8';
      const data = Buffer.from(await upstreamResponse.arrayBuffer());
      const extra = {};
      if (upstreamResponse.status === 429) {
        const retryAfter = upstreamResponse.headers.get('retry-after');
        if (retryAfter && /^\d{1,5}$/.test(retryAfter)) extra['Retry-After'] = retryAfter;
      }
      res.writeHead(upstreamResponse.status, { ...responseHeaders(contentType, data.length), ...extra });
      res.end(data);
    } catch (err) {
      // Never include request headers or config in the error response.
      logger.warn(`CurseForge proxy request failure: ${err && err.name ? err.name : 'request failed'}`);
      if (!res.headersSent) sendJson(res, 500, { error: 'proxy_error' });
      else res.destroy();
    }
  }

  return { configured: Boolean(apiKey), owns, handle };
}

module.exports = { createCurseForgeProxy, upstreamTarget, API_PREFIX, MAX_BODY_BYTES };
