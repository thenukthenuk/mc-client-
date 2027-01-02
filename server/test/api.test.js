'use strict';

const assert = require('node:assert/strict');
const fs = require('node:fs');
const http = require('node:http');
const os = require('node:os');
const path = require('node:path');
const test = require('node:test');
const { createApi } = require('../api');

function fakes() {
  const data = {};
  const users = new Map();
  return {
    data,
    store: {
      load: async () => ({ ...data }),
      write: async (updates) => {
        for (const [key, value] of Object.entries(updates)) {
          if (value === null) delete data[key];
          else data[key] = value;
        }
      },
    },
    auth: {
      signUp: async (email, password) => { users.set(email, password); return `uid-${email}`; },
      signIn: async (email, password) => {
        if (users.get(email) !== password) throw Object.assign(new Error(), { firebase: 'INVALID_LOGIN_CREDENTIALS' });
        return `uid-${email}`;
      },
    },
  };
}

test('accounts need a password, purchases expire, only friends chat, all stored remotely', async (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'solace-api-'));
  for (const [id, meta] of [['wings/aura_wings', '{"price":"$2"}'], ['capes/star', '{"tiers":["plus"]}']]) {
    fs.mkdirSync(path.join(dir, id), { recursive: true });
    fs.writeFileSync(path.join(dir, id, 'metadata.json'), meta);
  }
  let time = 1_000_000;
  const fake = fakes();
  let base;
  const start = async () => {
    const api = createApi({ ...fake, cosmeticsDir: dir, adminKey: 'secret', now: () => time });
    const server = http.createServer((req, res) => api.handle(req, res, (r, code, body) => { r.writeHead(code); r.end(JSON.stringify(body)); }));
    await new Promise((done) => server.listen(0, done));
    base = `http://127.0.0.1:${server.address().port}`;
    t.after(() => server.close());
    return async (method, url, body, token) => {
      const response = await fetch(`http://127.0.0.1:${server.address().port}${url}`, {
        method, headers: token ? { Authorization: `Bearer ${token}` } : {}, body: body && JSON.stringify(body),
      });
      return [response.status, await response.json()];
    };
  };
  let call = await start();
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));

  assert.equal((await call('POST', '/api/admin/subscriptions', { username: 'Alex', tier: 'plus', days: 1 }))[0], 401);
  await call('POST', '/api/admin/subscriptions', { username: 'Alex', tier: 'plusplus', days: 30 }, 'secret');
  await call('POST', '/api/admin/cosmetics', { username: 'Alex', cosmetic: 'wings/aura_wings', days: 1 }, 'secret');
  let [, profile] = await call('GET', '/api/players/alex');
  assert.deepEqual(profile.owned, ['capes/star', 'wings/aura_wings']);
  time += 40 * 86_400_000;
  [, profile] = await call('GET', '/api/players/alex');
  assert.equal(profile.tier, null);
  assert.deepEqual(profile.owned, []);

  assert.equal((await call('GET', '/api/account/check?username=Alex'))[1].registered, false);
  await call('POST', '/api/account/register', { username: 'Alex', email: 'a@x.io', password: 'password1' });
  await call('POST', '/api/account/register', { username: 'Steve', email: 's@x.io', password: 'password2' });
  assert.equal((await call('GET', '/api/account/check?username=alex'))[1].registered, true);
  assert.equal((await call('POST', '/api/account/login', { username: 'Alex', password: 'nope' }))[0], 401);
  const [, a] = await call('POST', '/api/account/login', { username: 'Alex', password: 'password1' });
  const [, b] = await call('POST', '/api/account/login', { username: 'Steve', password: 'password2' });
  assert.ok(!JSON.stringify((await call('GET', '/api/players/alex'))[1]).includes('a@x.io'));

  assert.equal((await call('POST', '/api/social/messages', { to: 'Steve', text: 'hi' }, a.token))[0], 403);
  await call('POST', '/api/social/request', { to: 'steve' }, a.token);
  await call('POST', '/api/social/accept', { to: 'Alex' }, b.token);
  await call('POST', '/api/social/messages', { to: 'Steve', text: 'hi' }, a.token);
  assert.ok(fake.data['messages/alex:steve'].includes('hi'));

  const png = Buffer.from('89504e470d0a1a0a0000000d49484452000000400000004008060000', 'hex');
  await call('POST', '/api/social/skin', { png: png.toString('base64'), slim: true }, a.token);

  // A restarted server reads everything back from the database
  call = await start();
  const [, chat] = await call('GET', '/api/social/messages?with=Alex', null, b.token);
  assert.equal(chat.messages[0].text, 'hi');

  // An owned, equipped cape is what the skin mod is given
  fs.writeFileSync(path.join(dir, 'capes', 'star', 'texture.png'), png);
  await call('POST', '/api/admin/subscriptions', { username: 'Alex', tier: 'plus', days: 5 }, 'secret');
  await call('POST', '/api/social/equip', { cosmetics: ['capes/star'] }, a.token);
  const [, worn] = await call('GET', '/csl/Alex.json');
  assert.equal((await fetch(new URL(`/csl/textures/${worn.textures.cape}`, base))).status, 200);
  const [, skin] = await call('GET', '/csl/Alex.json');
  assert.ok(fake.data[`skins/${skin.textures.slim}`]);
});
