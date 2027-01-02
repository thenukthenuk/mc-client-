'use strict';

const fs = require('fs');

/**
 * Loads KEY=value lines from a .env file into `env`. A variable the host has
 * already set (and left non-empty) wins. Values are taken literally, so `$`
 * in a CurseForge key is safe. A missing file is fine.
 */
function loadEnv(file, env = process.env) {
  let text;
  try {
    text = fs.readFileSync(file, 'utf8');
  } catch (error) {
    if (error && error.code === 'ENOENT') return;
    throw error;
  }
  for (const line of text.replace(/^\uFEFF/, '').split(/\r?\n/)) {
    const match = /^\s*(?:export\s+)?([A-Za-z_]\w*)\s*=\s*(.*?)\s*$/.exec(line);
    if (!match) continue;
    let [, key, value] = match;
    const quoted = /^(['"])(.*)\1$/.exec(value);
    if (quoted) value = quoted[2];
    if (value && !env[key]) env[key] = value;
  }
}

module.exports = { loadEnv };
