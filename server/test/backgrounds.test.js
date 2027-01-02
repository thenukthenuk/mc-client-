'use strict';

const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const test = require('node:test');
const { backgroundManifest, listBackgrounds, MIN_INTERVAL_SECONDS } = require('../backgrounds');

test('background folder lists only direct image files in a stable order', (t) => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'solace-backgrounds-'));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const dir = path.join(root, 'images');
  fs.mkdirSync(dir);
  for (const name of ['10 stars.png', '2 planet.JPG', 'space.webp', '.hidden.png', 'notes.txt']) {
    fs.writeFileSync(path.join(dir, name), name);
  }
  fs.mkdirSync(path.join(dir, 'nested'));
  fs.writeFileSync(path.join(dir, 'nested', 'ignored.png'), 'x');
  assert.deepEqual(listBackgrounds(dir), ['/images/2%20planet.JPG', '/images/10%20stars.png', '/images/space.webp']);
});

test('a missing background folder is an empty manifest, not an error', () => {
  const missing = path.join(os.tmpdir(), 'solace-backgrounds-does-not-exist-67072');
  assert.deepEqual(backgroundManifest(missing).images, []);
});

test('wallpaper interval cannot be shorter than three minutes or longer than an hour', () => {
  assert.equal(backgroundManifest('.', 1).intervalSeconds, MIN_INTERVAL_SECONDS);
  assert.equal(backgroundManifest('.', 240).intervalSeconds, 240);
  assert.equal(backgroundManifest('.', 999999).intervalSeconds, 3600);
  assert.equal(backgroundManifest('.', 'not-a-number').intervalSeconds, MIN_INTERVAL_SECONDS);
});
