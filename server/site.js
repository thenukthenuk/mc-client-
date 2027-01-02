'use strict';
// The sign-up page, the admin page and everything the admin uploads.

const crypto = require('crypto');
const fs = require('fs');
const path = require('path');
const { pipeline } = require('stream/promises');
const { Transform } = require('stream');
const { readCatalog } = require('./api');

const WEB = path.join(__dirname, 'web');
const PAGES = { '/signup': 'signup.html', '/admin': 'admin.html', '/web/signup.js': 'signup.js', '/web/admin.js': 'admin.js', '/web/preview.js': 'preview.js', '/web/steve.png': 'steve.png' };
const CSP = "default-src 'none'; script-src 'self'; connect-src 'self'; style-src 'unsafe-inline'; img-src 'self' data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
const OS = { windows: '.exe', linux: '.AppImage', macos: '.dmg' };
const ARCH = ['x86_64', 'aarch64'];
const SLUG = /^[a-z0-9_-]{1,40}$/;
const VERSION = /^\d{1,4}\.\d{1,4}\.\d{1,4}$/;

const newer = (a, b) => {
  const [x, y] = [a, b].map((v) => v.split('.').map(Number));
  for (let i = 0; i < 3; i++) if (x[i] !== y[i]) return x[i] - y[i];
  return 0;
};

function createSite({ cosmeticsDir, dataDir, adminKey, signingKeyFile }) {
  const releaseDir = path.join(dataDir, 'releases');
  const read = (name) => {
    try { return JSON.parse(fs.readFileSync(path.join(dataDir, name), 'utf8')); } catch { return []; }
  };
  const write = (name, value) => {
    fs.mkdirSync(dataDir, { recursive: true });
    fs.writeFileSync(path.join(dataDir, name), JSON.stringify(value, null, 2));
  };
  const note = (action) => write('history.json', [{ at: new Date().toISOString(), action }, ...read('history.json')].slice(0, 200));

  const send = (res, status, body) => {
    res.writeHead(status, { 'Content-Type': 'application/json', 'Cache-Control': 'no-store' });
    res.end(JSON.stringify(body));
  };
  const fail = (status, code) => Object.assign(new Error(code), { status, code });

  function admin(req) {
    if (!adminKey) throw fail(503, 'admin_key_not_configured');
    const digest = (v) => crypto.createHash('sha256').update(v).digest();
    const given = /^Bearer (.+)$/.exec(req.headers.authorization || '')?.[1] || '';
    if (!crypto.timingSafeEqual(digest(given), digest(adminKey))) throw fail(401, 'bad_admin_key');
  }

  async function body(req, limit) {
    const chunks = [];
    let size = 0;
    for await (const chunk of req) {
      size += chunk.length;
      if (size > limit) throw fail(413, 'too_large');
      chunks.push(chunk);
    }
    try { return JSON.parse(Buffer.concat(chunks)); } catch { throw fail(400, 'bad_json'); }
  }

  async function saveCosmetic(req) {
    const b = await body(req, 6_000_000);
    if (!SLUG.test(b.category) || !SLUG.test(b.id)) throw fail(400, 'bad_id');
    const dir = path.join(cosmeticsDir, b.category, b.id);
    const texture = b.texture ? Buffer.from(b.texture, 'base64') : null;
    const frames = b.frames ? Buffer.from(b.frames, 'base64') : null;
    if (frames && frames.subarray(0, 8).toString('hex') !== '89504e470d0a1a0a') throw fail(400, 'frames_not_png');
    if (texture && texture.subarray(0, 8).toString('hex') !== '89504e470d0a1a0a') throw fail(400, 'texture_not_png');
    for (const file of ['model', 'animation']) {
      if (b[file]) try { JSON.parse(b[file]); } catch { throw fail(400, `bad_${file}_json`); }
    }
    const exists = fs.existsSync(path.join(dir, 'metadata.json'));
    const has = (file) => Boolean(exists && fs.existsSync(path.join(dir, file)));
    if (b.category === 'emotes') {
      if (!b.animation && !has('animation.json')) throw fail(400, 'emote_needs_animation');
    } else if (!texture && !has('texture.png')) {
      throw fail(400, 'needs_texture');
    } else if (b.category !== 'capes' && !b.model && !has('model.json')) {
      throw fail(400, 'needs_model');
    }
    fs.mkdirSync(dir, { recursive: true });
    if (texture) {
      fs.writeFileSync(path.join(dir, 'texture.png'), texture);
      // A new still picture replaces any old animation
      fs.rmSync(path.join(dir, 'frames.png'), { force: true });
    }
    if (frames) fs.writeFileSync(path.join(dir, 'frames.png'), frames);
    if (b.model) fs.writeFileSync(path.join(dir, 'model.json'), b.model);
    if (b.animation) fs.writeFileSync(path.join(dir, 'animation.json'), b.animation);
    const tiers = Array.isArray(b.tiers) ? b.tiers.filter((t) => t === 'plus' || t === 'plusplus') : [];
    fs.writeFileSync(path.join(dir, 'metadata.json'), JSON.stringify({ name: String(b.name || b.id).slice(0, 40), price: String(b.price || '').slice(0, 20) || null, free: b.free === true, tiers }, null, 2));
    note(`${exists ? 'Updated' : 'Added'} cosmetic ${b.category}/${b.id}`);
    return { ok: true };
  }

  /** Changes the name, price or free flag and keeps everything else */
  async function editCosmetic(req) {
    const b = await body(req, 10_000);
    const [category, id] = String(b.id).split('/');
    if (!SLUG.test(category) || !SLUG.test(id || '')) throw fail(400, 'bad_id');
    const file = path.join(cosmeticsDir, category, id, 'metadata.json');
    if (!fs.existsSync(file)) throw fail(404, 'not_found');
    const meta = JSON.parse(fs.readFileSync(file, 'utf8').replace(/^\uFEFF/, ''));
    if (typeof b.name === 'string' && b.name.trim()) meta.name = b.name.trim().slice(0, 40);
    if (typeof b.price === 'string') meta.price = b.price.trim().slice(0, 20) || null;
    if (typeof b.free === 'boolean') meta.free = b.free;
    fs.writeFileSync(file, JSON.stringify(meta, null, 2));
    note(`Edited ${category}/${id}: ${meta.free ? 'free' : meta.price || 'no price'}`);
    return { ok: true };
  }

  async function saveRelease(req, query) {
    const os = query.get('os');
    const arch = query.get('arch');
    const version = query.get('version');
    if (!OS[os] || !ARCH.includes(arch) || !VERSION.test(version || '')) throw fail(400, 'bad_release');
    if (!fs.existsSync(signingKeyFile)) throw fail(503, 'no_signing_key');
    fs.mkdirSync(releaseDir, { recursive: true });
    const file = `solace-${version}-${os}-${arch}${OS[os]}`;
    const temp = path.join(releaseDir, `${file}.part`);
    const hash = crypto.createHash('sha256');
    let size = 0;
    try {
      await pipeline(req, new Transform({
        transform(chunk, _, done) {
          size += chunk.length;
          if (size > 400_000_000) return done(fail(413, 'too_large'));
          hash.update(chunk);
          done(null, chunk);
        },
      }), fs.createWriteStream(temp));
      if (size < 1000) throw fail(400, 'file_too_small');
      fs.renameSync(temp, path.join(releaseDir, file));
    } finally {
      fs.rmSync(temp, { force: true });
    }
    const sha256 = hash.digest('hex');
    // The launcher refuses a download whose signature does not match
    const signature = crypto.sign(null, Buffer.from(`${version}|${os}|${arch}|${sha256}`), fs.readFileSync(signingKeyFile, 'utf8')).toString('hex');
    const releases = read('releases.json').filter((r) => r.file !== file);
    releases.push({ os, arch, version, file, size, sha256, signature, notes: (query.get('notes') || '').slice(0, 1000), at: new Date().toISOString() });
    write('releases.json', releases);
    note(`Published ${version} for ${os} ${arch}`);
    return { ok: true };
  }

  async function route(req, res, url) {
    const at = `${req.method} ${url.pathname}`;
    if (at === 'GET /api/updates') {
      const best = read('releases.json')
        .filter((r) => r.os === url.searchParams.get('os') && r.arch === url.searchParams.get('arch'))
        .sort((a, b) => newer(b.version, a.version))[0];
      const current = url.searchParams.get('current') || '';
      const update = best && VERSION.test(current) && newer(best.version, current) > 0 ? best : null;
      return send(res, 200, { update });
    }
    const download = /^\/api\/updates\/file\/([A-Za-z0-9._-]+)$/.exec(url.pathname);
    if (download && req.method === 'GET') {
      const release = read('releases.json').find((r) => r.file === download[1]);
      if (!release) throw fail(404, 'not_found');
      res.writeHead(200, { 'Content-Type': 'application/octet-stream', 'Content-Length': release.size });
      return pipeline(fs.createReadStream(path.join(releaseDir, release.file)), res).catch(() => res.destroy());
    }

    admin(req);
    if (at === 'GET /api/admin/stats') {
      return send(res, 200, { cosmetics: readCatalog(cosmeticsDir), releases: read('releases.json'), history: read('history.json') });
    }
    if (at === 'POST /api/admin/cosmetic-files') return send(res, 200, await saveCosmetic(req));
    if (at === 'PATCH /api/admin/cosmetic-files') return send(res, 200, await editCosmetic(req));
    if (at === 'DELETE /api/admin/cosmetic-files') {
      const [category, id] = String(url.searchParams.get('id')).split('/');
      if (!SLUG.test(category) || !SLUG.test(id || '')) throw fail(400, 'bad_id');
      fs.rmSync(path.join(cosmeticsDir, category, id), { recursive: true, force: true });
      note(`Removed cosmetic ${category}/${id}`);
      return send(res, 200, { ok: true });
    }
    if (at === 'POST /api/admin/releases') return send(res, 200, await saveRelease(req, url.searchParams));
    if (at === 'DELETE /api/admin/releases') {
      const releases = read('releases.json');
      const gone = releases.find((r) => r.file === url.searchParams.get('file'));
      if (!gone) throw fail(404, 'not_found');
      fs.rmSync(path.join(releaseDir, gone.file), { force: true });
      write('releases.json', releases.filter((r) => r !== gone));
      note(`Removed release ${gone.file}`);
      return send(res, 200, { ok: true });
    }
    throw fail(404, 'not_found');
  }

  const pattern = /^\/(signup|admin|web\/((signup|admin|preview)\.js|steve\.png)|api\/updates(\/file\/[A-Za-z0-9._-]+)?|api\/admin\/(stats|cosmetic-files|releases))(\?|$)/;

  function handle(req, res) {
    const url = new URL(req.url, 'http://x');
    const page = PAGES[url.pathname];
    if (page && (req.method === 'GET' || req.method === 'HEAD')) {
      res.writeHead(200, {
        'Content-Type': page.endsWith('.js') ? 'text/javascript; charset=utf-8' : page.endsWith('.png') ? 'image/png' : 'text/html; charset=utf-8',
        'Content-Security-Policy': CSP,
        'X-Content-Type-Options': 'nosniff',
        'Cache-Control': 'no-cache',
      });
      return res.end(req.method === 'HEAD' ? undefined : fs.readFileSync(path.join(WEB, page)));
    }
    route(req, res, url).catch((error) => {
      if (!error.status) console.error(error);
      if (!res.headersSent) send(res, error.status || 500, { error: error.code && error.status ? error.code : 'server_error' });
    });
  }

  return { owns: (url) => pattern.test(url || ''), handle };
}

module.exports = { createSite };
