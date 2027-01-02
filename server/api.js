'use strict';
// Accounts, subscriptions, cosmetics, friends and chat. State lives in the
// Firebase database; this process keeps a copy in memory and writes changes back.

const crypto = require('crypto');
const fs = require('fs');
const path = require('path');

const TIERS = ['plus', 'plusplus'];
const NAME = /^[A-Za-z0-9_]{3,16}$/;
const DAY = 86_400_000;
const ONLINE_MS = 20_000;
const MAX_BODY = 65_536;
const MAX_MESSAGES = 200;

class Fail extends Error {
  constructor(status, code) { super(code); this.status = status; this.code = code; }
}

function readCatalog(root) {
  const out = [];
  const dirs = (dir) => {
    try { return fs.readdirSync(dir, { withFileTypes: true }).filter((e) => e.isDirectory() && /^[a-z0-9_-]+$/.test(e.name)).map((e) => e.name); } catch { return []; }
  };
  for (const category of dirs(root)) {
    for (const id of dirs(path.join(root, category))) {
      const dir = path.join(root, category, id);
      let meta;
      try { meta = JSON.parse(fs.readFileSync(path.join(dir, 'metadata.json'), 'utf8').replace(/^\uFEFF/, '')); } catch { continue; }
      // The stamp changes with the file, so launchers only download what changed
      const url = (file) => {
        try { return `/solace/cosmetics/${category}/${id}/${file}?v=${Math.floor(fs.statSync(path.join(dir, file)).mtimeMs)}`; } catch { return null; }
      };
      out.push({
        id: `${category}/${id}`,
        category,
        name: String(meta.name || id),
        price: meta.price ? String(meta.price) : null,
        free: meta.free === true,
        tiers: Array.isArray(meta.tiers) ? meta.tiers.filter((t) => TIERS.includes(t)) : [],
        model: url('model.json'),
        texture: url('texture.png'),
        animation: url('animation.json'),
        // Animated capes: frames stacked top to bottom, shown in the wardrobe
        frames: url('frames.png'),
        frameMs: Math.min(2000, Math.max(40, Number(meta.frameMs) || 120)),
      });
    }
  }
  return out.sort((a, b) => a.id.localeCompare(b.id));
}

/** The database holds one string per entry, so nulls and `/` in ids survive */
function toEntries(db) {
  const out = { 'meta/seq': JSON.stringify(db.seq), 'meta/friends': JSON.stringify(db.friends), 'meta/requests': JSON.stringify(db.requests) };
  for (const [k, p] of Object.entries(db.players)) out[`players/${k}`] = JSON.stringify(p);
  for (const [k, m] of Object.entries(db.messages)) out[`messages/${k}`] = JSON.stringify(m);
  for (const [k, s] of Object.entries(db.skins)) out[`skins/${k}`] = JSON.stringify(s);
  return out;
}

function fromEntries(entries) {
  const db = { players: {}, friends: [], requests: [], messages: {}, skins: {}, seq: 0 };
  for (const [at, text] of Object.entries(entries)) {
    const [group, k] = at.split('/');
    if (group === 'meta') db[k] = JSON.parse(text);
    else db[group][k] = JSON.parse(text);
  }
  return db;
}

function createApi({ store, auth, cosmeticsDir, adminKey, storeUrl, now = Date.now, mojang = fetch }) {
  let db = null;
  let saved = {};
  let loading = null;
  let writing = Promise.resolve();
  const seen = new Map(); // presence is not worth a database write

  /** Nothing is served or written until the database has been read once */
  function ready() {
    if (db) return Promise.resolve();
    if (!store) return Promise.reject(new Fail(503, 'firebase_not_configured'));
    loading ||= store.load().then(
      (entries) => { db = fromEntries(entries); saved = entries; },
      (error) => { loading = null; console.error(error.message); throw new Fail(503, 'database_unavailable'); },
    );
    return loading;
  }

  /** Writes what changed. A failed write is retried by the next one. */
  function flush() {
    const run = writing.then(async () => {
      const current = toEntries(db);
      const updates = {};
      for (const [at, text] of Object.entries(current)) if (saved[at] !== text) updates[at] = text;
      for (const at of Object.keys(saved)) if (!(at in current)) updates[at] = null;
      if (!Object.keys(updates).length) return;
      await store.write(updates);
      saved = current;
    });
    writing = run.catch(() => {});
    return run.catch((error) => { console.error(error.message); throw new Fail(503, 'database_unavailable'); });
  }
  const save = () => {};

  const key = (name) => {
    if (typeof name !== 'string' || !NAME.test(name)) throw new Fail(400, 'bad_username');
    return name.toLowerCase();
  };
  const player = (name) => {
    const k = key(name);
    db.players[k] ||= { name, cosmetics: {}, equipped: [] };
    return db.players[k];
  };
  const alive = (expiresAt) => expiresAt === null || expiresAt > now();

  /** Removes everything whose time is over */
  function prune() {
    if (!db) return;
    for (const p of Object.values(db.players)) {
      if (p.subscription && !alive(p.subscription.expiresAt)) delete p.subscription;
      for (const [id, expiresAt] of Object.entries(p.cosmetics)) {
        if (!alive(expiresAt)) delete p.cosmetics[id];
      }
    }
  }

  function owns(p, item) {
    if (item.free || Object.hasOwn(p.cosmetics, item.id)) return true;
    const tier = p.subscription?.tier;
    // plusplus includes everything plus does
    return Boolean(tier) && (item.tiers.includes(tier) || (tier === 'plusplus' && item.tiers.includes('plus')));
  }

  function profile(name) {
    prune();
    const k = key(name);
    const p = db.players[k] || { name, cosmetics: {}, equipped: [] };
    const owned = readCatalog(cosmeticsDir).filter((item) => owns(p, item)).map((item) => item.id);
    const tier = p.subscription?.tier || null;
    return {
      username: p.name,
      tier,
      tierExpiresAt: p.subscription?.expiresAt ?? null,
      icon: `/solace/icons/${tier || 'normal'}.png`,
      owned,
      equipped: p.equipped.filter((id) => owned.includes(id)),
    };
  }

  /** `days`, an ISO `expiresAt`, or neither when `permanent` is allowed */
  function expiry(body, current, permanent) {
    if (body.days !== undefined) {
      if (!(Number(body.days) > 0 && Number(body.days) <= 3650)) throw new Fail(400, 'bad_days');
      // Buying again adds to the time left
      return Math.max(now(), current || 0) + Number(body.days) * DAY;
    }
    if (body.expiresAt !== undefined) {
      const at = Date.parse(body.expiresAt);
      if (!(at > now())) throw new Fail(400, 'bad_expiresAt');
      return at;
    }
    if (permanent && body.permanent === true) return null;
    throw new Fail(400, 'missing_duration');
  }

  const hash = (token) => crypto.createHash('sha256').update(token).digest('hex');
  const bearer = (req) => /^Bearer (.+)$/.exec(req.headers.authorization || '')?.[1] || '';

  function signedIn(req) {
    const token = bearer(req);
    const wanted = token && hash(token);
    const found = wanted && Object.values(db.players).find((p) => p.sessions?.includes(wanted));
    if (!found) throw new Fail(401, 'not_signed_in');
    seen.set(found.name.toLowerCase(), now());
    return found;
  }

  /** A new sign-in for one PC; the oldest of more than five drops off */
  function session(p) {
    const token = crypto.randomBytes(32).toString('hex');
    p.sessions = [...(p.sessions || []), hash(token)].slice(-5);
    seen.set(p.name.toLowerCase(), now());
    return { token };
  }

  function admin(req) {
    if (!adminKey) throw new Fail(503, 'admin_key_not_configured');
    const a = Buffer.from(hash(bearer(req)));
    if (!crypto.timingSafeEqual(a, Buffer.from(hash(adminKey)))) throw new Fail(401, 'bad_admin_key');
  }

  const pair = (a, b) => [a, b].sort().join(':');
  const areFriends = (a, b) => db.friends.includes(pair(a, b));
  const display = (k) => db.players[k]?.name || k;

  const problems = [
    [/EMAIL_EXISTS/, 409, 'email_in_use'],
    [/WEAK_PASSWORD/, 400, 'weak_password'],
    [/INVALID_EMAIL/, 400, 'bad_email'],
    [/INVALID_PASSWORD|INVALID_LOGIN|EMAIL_NOT_FOUND/, 401, 'wrong_password'],
    [/TOO_MANY/, 429, 'too_many_attempts'],
  ];
  async function firebase(run) {
    if (!auth) throw new Fail(503, 'firebase_not_configured');
    try {
      return await run();
    } catch (error) {
      const known = problems.find(([pattern]) => pattern.test(error.firebase || ''));
      if (known) throw new Fail(known[1], known[2]);
      console.error(error.firebase || error.message);
      throw new Fail(503, 'firebase_not_configured');
    }
  }
  const registering = new Set();
  const failures = new Map();

  async function account(at, req, url, body) {
    if (at === 'GET /api/account/check') {
      return { registered: Boolean(db.players[key(url.searchParams.get('username'))]?.uid) };
    }
    const k = key(body.username);
    if (at === 'POST /api/account/register') {
      if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(body.email || '')) throw new Fail(400, 'bad_email');
      if (String(body.password || '').length < 8) throw new Fail(400, 'weak_password');
      if (db.players[k]?.uid || db.players[k]?.premium || registering.has(k)) throw new Fail(409, 'username_taken');
      registering.add(k);
      try {
        const uid = await firebase(() => auth.signUp(body.email, body.password));
        // Sign-ins made before accounts had passwords no longer count
        Object.assign(player(body.username), { name: body.username, uid, email: body.email, sessions: [] });
        return { ok: true };
      } finally {
        registering.delete(k);
      }
    }
    if (at === 'POST /api/account/login') {
      const p = db.players[k];
      if (!p?.uid) throw new Fail(404, 'player_not_found');
      const recent = (failures.get(k) || []).filter((t) => now() - t < 900_000);
      if (recent.length >= 10) throw new Fail(429, 'too_many_attempts');
      failures.set(k, [...recent, now()]);
      const uid = await firebase(() => auth.signIn(p.email, String(body.password || '')));
      if (uid !== p.uid) throw new Fail(401, 'wrong_password');
      failures.delete(k);
      return session(p);
    }
    if (at === 'POST /api/account/microsoft') {
      // Mojang confirms the launcher holds this account, without us seeing its token
      if (!/^[a-f0-9]{32}$/.test(body.serverId || '')) throw new Fail(400, 'bad_server_id');
      const response = await mojang(`https://sessionserver.mojang.com/session/minecraft/hasJoined?username=${body.username}&serverId=${body.serverId}`, { signal: AbortSignal.timeout(15_000) });
      if (response.status !== 200) throw new Fail(401, 'not_verified');
      const p = player(body.username);
      if (!p.premium) {
        // The real owner takes the name back from whoever registered it
        delete p.uid;
        delete p.email;
        p.sessions = [];
        p.premium = true;
      }
      p.name = body.username;
      return session(p);
    }
    throw new Fail(404, 'not_found');
  }

  function route(req, url, body) {
    const at = `${req.method} ${url.pathname}`;

    if (at === 'GET /api/cosmetics') return { storeUrl: storeUrl || null, items: readCatalog(cosmeticsDir) };
    if (at === 'GET /api/players') {
      const names = (url.searchParams.get('names') || '').split(',').filter((n) => NAME.test(n)).slice(0, 100);
      return { players: names.map(profile) };
    }
    const one = /^\/api\/players\/([^/]+)$/.exec(url.pathname);
    if (one && req.method === 'GET') return profile(one[1]);

    if (url.pathname.startsWith('/api/admin/')) {
      admin(req);
      prune();
      if (at === 'GET /api/admin/players') return { players: Object.values(db.players).map((p) => profile(p.name)) };
      if (at === 'POST /api/admin/subscriptions') {
        if (!TIERS.includes(body.tier)) throw new Fail(400, 'bad_tier');
        const p = player(body.username);
        const same = p.subscription?.tier === body.tier ? p.subscription.expiresAt : 0;
        p.subscription = { tier: body.tier, expiresAt: expiry(body, same, false) };
        save();
        return profile(p.name);
      }
      if (at === 'DELETE /api/admin/subscriptions') {
        const p = player(body.username);
        delete p.subscription;
        save();
        return profile(p.name);
      }
      if (at === 'POST /api/admin/cosmetics') {
        if (!readCatalog(cosmeticsDir).some((c) => c.id === body.cosmetic)) throw new Fail(404, 'unknown_cosmetic');
        const p = player(body.username);
        const current = p.cosmetics[body.cosmetic];
        // A permanent grant is never shortened
        if (current !== null) p.cosmetics[body.cosmetic] = expiry(body, current, true);
        save();
        return profile(p.name);
      }
      if (at === 'DELETE /api/admin/cosmetics') {
        const p = player(body.username);
        delete p.cosmetics[body.cosmetic];
        save();
        return profile(p.name);
      }
      if (at === 'DELETE /api/admin/accounts') {
        // Frees a name claimed by the wrong person; purchases stay
        const p = player(body.username);
        delete p.premium;
        delete p.uid;
        delete p.email;
        p.sessions = [];
        save();
        return { ok: true };
      }
    }

    // What the CustomSkinLoader mod asks for while playing
    const csl = /^\/csl\/([A-Za-z0-9_]{3,16})\.json$/.exec(url.pathname);
    if (csl && req.method === 'GET') {
      const found = db.players[csl[1].toLowerCase()];
      const textures = {};
      if (found?.skin) textures[found.skin.slim ? 'slim' : 'default'] = found.skin.hash;
      const cape = found && profile(found.name).equipped.find((id) => id.startsWith('capes/'));
      const png = cape && capePng(cape);
      if (png) textures.cape = digest(png);
      if (!Object.keys(textures).length) throw new Fail(404, 'no_skin');
      return { username: csl[1], textures };
    }

    if (url.pathname.startsWith('/api/social/')) {
      const me = signedIn(req);
      const mine = me.name.toLowerCase();

      if (at === 'POST /api/social/skin') {
        // No picture means: use the Mojang skin again
        if (!body.png) {
          delete me.skin;
        } else {
          const png = Buffer.from(String(body.png), 'base64');
          const isPng = png.length > 24 && png.length <= 40_000 && png.subarray(0, 8).toString('hex') === '89504e470d0a1a0a';
          if (!isPng || png.readUInt32BE(16) !== 64 || ![64, 32].includes(png.readUInt32BE(20))) throw new Fail(400, 'bad_skin');
          const digest = crypto.createHash('sha256').update(png).digest('hex');
          db.skins[digest] = png.toString('base64');
          me.skin = { hash: digest, slim: body.slim === true };
        }
        save();
        return { ok: true };
      }

      if (at === 'GET /api/social/state') {
        return {
          friends: db.friends.map((f) => f.split(':')).filter((f) => f.includes(mine))
            .map((f) => (f[0] === mine ? f[1] : f[0]))
            .map((k) => ({ username: display(k), online: now() - (seen.get(k) || 0) < ONLINE_MS })),
          incoming: db.requests.filter((r) => r.to === mine).map((r) => display(r.from)),
          outgoing: db.requests.filter((r) => r.from === mine).map((r) => display(r.to)),
        };
      }
      if (at === 'POST /api/social/equip') {
        const owned = profile(me.name).owned;
        const wanted = Array.isArray(body.cosmetics) ? body.cosmetics.slice(0, 12) : [];
        me.equipped = wanted.filter((id) => owned.includes(id));
        save();
        return { equipped: me.equipped };
      }
      if (at === 'GET /api/social/messages') {
        const other = key(url.searchParams.get('with'));
        if (!areFriends(mine, other)) throw new Fail(403, 'not_friends');
        return { messages: (db.messages[pair(mine, other)] || []).map((m) => ({ ...m, from: display(m.from) })) };
      }

      const to = key(body.to);
      if (to === mine) throw new Fail(400, 'that_is_you');
      const between = (r) => (r.from === mine && r.to === to) || (r.from === to && r.to === mine);

      if (at === 'POST /api/social/request') {
        if (!(db.players[to]?.sessions?.length || db.players[to]?.uid)) throw new Fail(404, 'player_not_found');
        if (areFriends(mine, to)) throw new Fail(409, 'already_friends');
        if (db.requests.some((r) => r.from === to && r.to === mine)) {
          db.requests = db.requests.filter((r) => !between(r));
          db.friends.push(pair(mine, to));
        } else if (!db.requests.some(between)) {
          if (db.requests.filter((r) => r.from === mine).length >= 50) throw new Fail(429, 'too_many_requests');
          db.requests.push({ from: mine, to });
        }
        save();
        return { ok: true };
      }
      if (at === 'POST /api/social/accept') {
        if (!db.requests.some((r) => r.from === to && r.to === mine)) throw new Fail(404, 'no_request');
        db.requests = db.requests.filter((r) => !between(r));
        db.friends.push(pair(mine, to));
        save();
        return { ok: true };
      }
      if (at === 'POST /api/social/remove') {
        db.requests = db.requests.filter((r) => !between(r));
        db.friends = db.friends.filter((f) => f !== pair(mine, to));
        delete db.messages[pair(mine, to)];
        save();
        return { ok: true };
      }
      if (at === 'POST /api/social/messages') {
        if (!areFriends(mine, to)) throw new Fail(403, 'not_friends');
        const text = typeof body.text === 'string' ? body.text.trim().slice(0, 500) : '';
        if (!text) throw new Fail(400, 'empty_message');
        const chat = (db.messages[pair(mine, to)] ||= []);
        chat.push({ id: ++db.seq, from: mine, text, at: now() });
        chat.splice(0, chat.length - MAX_MESSAGES);
        save();
        return { ok: true };
      }
    }
    throw new Fail(404, 'not_found');
  }

  const owned = /^\/(api\/(cosmetics|players|admin|social|account)|csl)(\/|\?|$)/;

  const digest = (data) => crypto.createHash('sha256').update(data).digest('hex');
  /** Only ids that are in the catalog are ever read from disk */
  function capePng(id) {
    if (!readCatalog(cosmeticsDir).some((item) => item.id === id && item.texture)) return null;
    return fs.readFileSync(path.join(cosmeticsDir, ...id.split('/'), 'texture.png'));
  }
  function capeByHash(hash) {
    for (const item of readCatalog(cosmeticsDir)) {
      const png = item.category === 'capes' && capePng(item.id);
      if (png && digest(png) === hash) return png;
    }
    return null;
  }

  function handle(req, res, reply) {
    const texture = /^\/csl\/textures\/([0-9a-f]{64})$/.exec(req.url || '');
    if (texture) {
      return ready().then(() => {
        const found = db.skins[texture[1]];
        const png = found ? Buffer.from(found, 'base64') : capeByHash(texture[1]);
        if (!png) return reply(res, 404, { error: 'not_found' });
        res.writeHead(200, { 'Content-Type': 'image/png', 'Content-Length': png.length, 'Cache-Control': 'public, max-age=86400' });
        res.end(png);
      }).catch((error) => reply(res, error.status || 500, { error: error.code || 'server_error' }));
    }
    const chunks = [];
    let size = 0;
    req.on('data', (chunk) => {
      size += chunk.length;
      if (size <= MAX_BODY) chunks.push(chunk);
    });
    req.on('end', async () => {
      try {
        if (size > MAX_BODY) throw new Fail(413, 'too_large');
        let body = {};
        if (chunks.length) {
          try { body = JSON.parse(Buffer.concat(chunks).toString('utf8')) || {}; } catch { throw new Fail(400, 'bad_json'); }
        }
        const url = new URL(req.url, 'http://x');
        const at = `${req.method} ${url.pathname}`;
        // The catalog is plain files and works without the database
        if (at !== 'GET /api/cosmetics') await ready();
        const result = url.pathname.startsWith('/api/account/')
          ? await account(at, req, url, body)
          : route(req, url, body);
        // A purchase or message is only confirmed once Firebase has it
        if (at !== 'GET /api/cosmetics') {
          if (req.method === 'GET') flush().catch(() => {});
          else await flush();
        }
        reply(res, 200, result);
      } catch (error) {
        if (!(error instanceof Fail)) console.error(error);
        reply(res, error.status || 500, { error: error.code && error.status ? error.code : 'server_error' });
      }
    });
  }

  const tidy = () => ready().then(() => { prune(); return flush(); }).catch(() => {});
  return { owns: (url) => owned.test(url || ''), handle, prune: tidy };
}

module.exports = { createApi, readCatalog };
