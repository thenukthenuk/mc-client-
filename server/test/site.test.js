'use strict';

const assert = require('node:assert/strict');
const crypto = require('node:crypto');
const fs = require('node:fs');
const http = require('node:http');
const os = require('node:os');
const path = require('node:path');
const test = require('node:test');
const { createSite } = require('../site');

test('only the admin uploads, and updates are signed', async (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'solace-site-'));
  const { publicKey, privateKey } = crypto.generateKeyPairSync('ed25519');
  const keyFile = path.join(dir, 'key.pem');
  fs.writeFileSync(keyFile, privateKey.export({ type: 'pkcs8', format: 'pem' }));
  const site = createSite({ cosmeticsDir: path.join(dir, 'c'), dataDir: path.join(dir, 'd'), adminKey: 'k', signingKeyFile: keyFile });
  const server = http.createServer((req, res) => site.handle(req, res));
  await new Promise((done) => server.listen(0, done));
  t.after(() => { server.close(); fs.rmSync(dir, { recursive: true, force: true }); });
  const base = `http://127.0.0.1:${server.address().port}`;
  const admin = (url, method, body) => fetch(base + url, { method, body, headers: { Authorization: 'Bearer k' } });

  assert.equal((await fetch(`${base}/api/admin/stats`)).status, 401);
  assert.match(await (await fetch(`${base}/signup`)).text(), /Create account/);
  assert.equal((await fetch(`${base}/web/preview.js`)).status, 200);
  assert.equal((await fetch(`${base}/web/steve.png`)).headers.get('content-type'), 'image/png');

  const texture = Buffer.from('89504e470d0a1a0a00', 'hex').toString('base64');
  assert.equal((await admin('/api/admin/cosmetic-files', 'POST', JSON.stringify({ category: '..', id: 'x', texture }))).status, 400);
  assert.equal((await admin('/api/admin/cosmetic-files', 'POST', JSON.stringify({ category: 'capes', id: 'red', name: 'Red', free: true, texture }))).status, 200);

  assert.equal((await admin('/api/admin/cosmetic-files', 'PATCH', JSON.stringify({ id: 'capes/red', price: '$5', free: false }))).status, 200);
  const { cosmetics } = await (await admin('/api/admin/stats', 'GET')).json();
  assert.equal(cosmetics[0].price, '$5');
  assert.equal(cosmetics[0].free, false);

  const build = crypto.randomBytes(4000);
  assert.equal((await admin('/api/admin/releases?os=windows&arch=x86_64&version=9.0.0', 'POST', build)).status, 200);
  const { update } = await (await fetch(`${base}/api/updates?os=windows&arch=x86_64&current=2.15.0`)).json();
  assert.equal(update.sha256, crypto.createHash('sha256').update(build).digest('hex'));
  assert.ok(crypto.verify(null, Buffer.from(`9.0.0|windows|x86_64|${update.sha256}`), publicKey, Buffer.from(update.signature, 'hex')));
  assert.deepEqual(Buffer.from(await (await fetch(`${base}/api/updates/file/${update.file}`)).arrayBuffer()), build);
  assert.equal((await (await fetch(`${base}/api/updates?os=windows&arch=x86_64&current=9.0.0`)).json()).update, null);
});
