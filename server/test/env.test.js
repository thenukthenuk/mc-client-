'use strict';

const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const test = require('node:test');
const { loadEnv } = require('../env');

test('.env values load literally and never override the host', (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'solace-env-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const file = path.join(dir, '.env');
  fs.writeFileSync(file, "\uFEFF# note\r\nCURSEFORGE_API_KEY='$2a$10$abc#x'\r\nPORT=9000\r\nHOST=\r\n");
  const env = { PORT: '3000' };
  loadEnv(file, env);
  assert.deepEqual(env, { PORT: '3000', CURSEFORGE_API_KEY: '$2a$10$abc#x' });
  loadEnv(path.join(dir, 'missing'), env);
});
