'use strict';
// Firebase over its REST APIs, so the server needs no npm packages. Only this
// process talks to Firebase; the launcher never sees any key.

const crypto = require('crypto');
const fs = require('fs');

const b64 = (value) => Buffer.from(typeof value === 'string' ? value : JSON.stringify(value)).toString('base64url');

/** Realtime Database: every entry is a JSON string at solace/<path> */
function database({ serviceAccountFile, databaseURL }) {
  const account = JSON.parse(fs.readFileSync(serviceAccountFile, 'utf8'));
  let cached = null;
  async function token() {
    if (cached && cached.until > Date.now()) return cached.value;
    const iat = Math.floor(Date.now() / 1000);
    const unsigned = `${b64({ alg: 'RS256', typ: 'JWT' })}.${b64({
      iss: account.client_email,
      scope: 'https://www.googleapis.com/auth/firebase.database https://www.googleapis.com/auth/userinfo.email',
      aud: account.token_uri,
      iat,
      exp: iat + 3600,
    })}`;
    const signature = crypto.sign('RSA-SHA256', Buffer.from(unsigned), account.private_key).toString('base64url');
    const response = await fetch(account.token_uri, {
      method: 'POST',
      body: new URLSearchParams({ grant_type: 'urn:ietf:params:oauth:grant-type:jwt-bearer', assertion: `${unsigned}.${signature}` }),
      signal: AbortSignal.timeout(15_000),
    });
    if (!response.ok) throw new Error(`Firebase sign-in failed (${response.status})`);
    const body = await response.json();
    cached = { value: body.access_token, until: Date.now() + (body.expires_in - 120) * 1000 };
    return cached.value;
  }

  async function call(method, body) {
    const response = await fetch(`${databaseURL.replace(/\/+$/, '')}/solace.json`, {
      method,
      headers: { Authorization: `Bearer ${await token()}` },
      body: body && JSON.stringify(body),
      signal: AbortSignal.timeout(15_000),
    });
    if (!response.ok) throw new Error(`Firebase database ${method} failed (${response.status})`);
    return response.json();
  }

  return {
    /** Flat map of `group/key` to string */
    async load() {
      const tree = (await call('GET')) || {};
      const out = {};
      for (const [group, entries] of Object.entries(tree)) {
        for (const [key, value] of Object.entries(entries || {})) out[`${group}/${key}`] = value;
      }
      return out;
    },
    /** A null value deletes the entry */
    write: (updates) => call('PATCH', updates),
  };
}

/** Firebase Authentication with email and password */
function auth({ apiKey }) {
  async function call(method, body) {
    const response = await fetch(`https://identitytoolkit.googleapis.com/v1/accounts:${method}?key=${encodeURIComponent(apiKey)}`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ ...body, returnSecureToken: true }),
      signal: AbortSignal.timeout(15_000),
    });
    const reply = await response.json().catch(() => ({}));
    if (!response.ok) throw Object.assign(new Error('firebase_auth'), { firebase: String(reply.error?.message || response.status) });
    return reply.localId;
  }
  return {
    signUp: (email, password) => call('signUp', { email, password }),
    signIn: (email, password) => call('signInWithPassword', { email, password }),
  };
}

module.exports = { database, auth };
