'use strict';

const assert = require('node:assert/strict');
const http = require('node:http');
const test = require('node:test');
const { createCurseForgeProxy, MAX_BODY_BYTES } = require('../curseforge-proxy');

const SERVER_KEY = 'test-server-only-key';

async function listen(server) {
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  return `http://127.0.0.1:${server.address().port}`;
}

async function setup(t, options = {}) {
  const calls = [];
  const upstream = http.createServer(async (req, res) => {
    const chunks = [];
    for await (const chunk of req) chunks.push(chunk);
    calls.push({ method: req.method, url: req.url, headers: req.headers, body: Buffer.concat(chunks).toString() });
    if (req.url.startsWith('/v1/mods/boom')) {
      req.socket.destroy();
      return;
    }
    if (req.url.startsWith('/v1/mods/limited')) {
      res.writeHead(429, { 'Content-Type': 'application/json', 'Retry-After': '3' });
      res.end(JSON.stringify({ error: 'rate limited' }));
      return;
    }
    res.writeHead(200, { 'Content-Type': 'application/json', 'Set-Cookie': 'upstream-cookie=hidden' });
    res.end(JSON.stringify({ data: [{ id: 1, name: 'Server test project' }], sawPath: req.url }));
  });
  const origin = await listen(upstream);
  t.after(() => upstream.close());
  const logs = [];
  const proxy = createCurseForgeProxy({
    apiKey: 'apiKey' in options ? options.apiKey : SERVER_KEY,
    origin,
    timeoutMs: 1000,
    logger: { warn: (message) => logs.push(message) },
  });
  const server = http.createServer((req, res) => proxy.handle(req, res));
  const base = await listen(server);
  t.after(() => server.close());
  return { base, calls, logs };
}

test('GET keeps the search query while replacing any client credential', async (t) => {
  const { base, calls } = await setup(t);
  const response = await fetch(`${base}/api/curseforge/v1/mods/search?gameId=432&classId=6&pageSize=1`, {
    headers: { 'x-api-key': 'client-key-must-not-be-forwarded', authorization: 'Bearer client-token' },
  });
  const text = await response.text();
  assert.equal(response.status, 200);
  assert.equal(response.headers.get('set-cookie'), null);
  assert.match(response.headers.get('content-type'), /^application\/json/);
  assert.equal(JSON.parse(text).data[0].name, 'Server test project');
  assert.equal(text.includes(SERVER_KEY), false);
  assert.equal(calls.length, 1);
  assert.equal(calls[0].method, 'GET');
  assert.equal(calls[0].url, '/v1/mods/search?gameId=432&classId=6&pageSize=1');
  assert.equal(calls[0].headers['x-api-key'], SERVER_KEY);
  assert.equal(calls[0].headers.authorization, undefined);
});

test('missing or whitespace-only server key returns 503 without contacting CurseForge', async (t) => {
  for (const apiKey of [undefined, '', '   ']) {
    const { base, calls } = await setup(t, { apiKey });
    const response = await fetch(`${base}/api/curseforge/v1/mods/search?gameId=432`);
    assert.equal(response.status, 503);
    assert.deepEqual(await response.json(), { error: 'curseforge_not_configured' });
    assert.equal(calls.length, 0);
  }
});

test('POST forwards JSON and strips credentials; disallowed path and method are rejected', async (t) => {
  const { base, calls } = await setup(t);
  const response = await fetch(`${base}/api/curseforge/v1/mods`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', 'x-api-key': 'client-key-must-not-be-forwarded' },
    body: JSON.stringify({ modIds: [10, 20] }),
  });
  assert.equal(response.status, 200);
  assert.equal(calls.length, 1);
  assert.equal(calls[0].method, 'POST');
  assert.equal(calls[0].body, '{"modIds":[10,20]}');
  assert.equal(calls[0].headers['content-type'], 'application/json');
  assert.equal(calls[0].headers['x-api-key'], SERVER_KEY);

  for (const target of [
    '/api/curseforge/v1/user',
    '/api/curseforge/v1/mods/../user',
    '/api/curseforge/v1/mods/%2e%2e/user',
    '/api/curseforge/v10/mods',
  ]) {
    const bad = await fetch(`${base}${target}`);
    assert.equal(bad.status, 404, target);
  }
  const method = await fetch(`${base}/api/curseforge/v1/mods`, { method: 'DELETE' });
  assert.equal(method.status, 405);
  assert.equal(calls.length, 1);
  assert.equal(calls[0].headers['x-api-key'], SERVER_KEY);
});

test('POST requires a JSON body and enforces the body-size limit before forwarding', async (t) => {
  const { base, calls } = await setup(t);
  const text = await fetch(`${base}/api/curseforge/v1/mods`, {
    method: 'POST',
    headers: { 'content-type': 'text/plain' },
    body: '{"modIds":[1]}',
  });
  assert.equal(text.status, 415);
  const empty = await fetch(`${base}/api/curseforge/v1/mods`, {
    method: 'POST', headers: { 'content-type': 'application/json' },
  });
  assert.equal(empty.status, 400);
  const huge = await fetch(`${base}/api/curseforge/v1/mods`, {
    method: 'POST', headers: { 'content-type': 'application/json' },
    body: 'x'.repeat(MAX_BODY_BYTES + 1),
  });
  assert.equal(huge.status, 413);
  assert.equal(calls.length, 0);
});

test('upstream failures use generic errors and never leak the key or forwarded headers', async (t) => {
  const { base, logs } = await setup(t);
  const unavailable = await fetch(`${base}/api/curseforge/v1/mods/boom`);
  assert.equal(unavailable.status, 502);
  const body = await unavailable.text();
  assert.equal(body, '{"error":"upstream_unavailable"}');
  assert.equal(body.includes(SERVER_KEY), false);
  assert.equal(logs.join('\n').includes(SERVER_KEY), false);

  const limited = await fetch(`${base}/api/curseforge/v1/mods/limited`);
  assert.equal(limited.status, 429);
  assert.equal(limited.headers.get('retry-after'), '3');
  assert.deepEqual(await limited.json(), { error: 'rate limited' });
});

test('proxy only claims paths under its own prefix', () => {
  const proxy = createCurseForgeProxy({ apiKey: SERVER_KEY });
  assert.equal(proxy.configured, true);
  assert.equal(proxy.owns('/api/curseforge/v1/mods/search?x=1'), true);
  assert.equal(proxy.owns('/api/curseforge'), true);
  assert.equal(proxy.owns('/api/curseforge-other/v1/mods'), false);
  assert.equal(proxy.owns('/solace/tos.json'), false);
});
