'use strict';
// Makes a new update signing key. Put the printed public key in
// packages/solace_common/src/constants.rs (SOLACE_UPDATE_KEY) and rebuild.
const crypto = require('crypto');
const fs = require('fs');
const path = require('path');
const { publicKey, privateKey } = crypto.generateKeyPairSync('ed25519');
fs.writeFileSync(path.join(__dirname, 'update-key.pem'), privateKey.export({ type: 'pkcs8', format: 'pem' }), { mode: 0o600 });
console.log(publicKey.export({ type: 'spki', format: 'der' }).subarray(-32).toString('hex'));
