# Server setup
1. **Make a new Firebase key first.** Firebase console > Project settings >
   Service accounts > Manage service account permissions > your account > Keys:
   delete the old key and add a new JSON key. Never share it or commit it.
2. Upload it next to `server.js` as `serviceAccount.json` (not inside `public/`).
3. Copy `.env.example` to `.env`. Fill `ADMIN_API_KEY` (long random text),
   `STORE_URL`.
4. Realtime Database > Rules: `{ "rules": { ".read": false, ".write": false } }`
5. Start `server.js`. The console says if Firebase is not set up.

## Pages
- `http://15.235.182.83:2074/signup` for players, `/admin` for you (needs `ADMIN_API_KEY`).
- Over plain HTTP, passwords and the admin key travel unencrypted. Move to HTTPS
  with a domain before real players sign up.

## Publishing an update
1. Raise `version` in the top `Cargo.toml` (e.g. 2.16.0) and build.
2. Upload the `-setup.exe` on `/admin` under the same version number.
Keep `update-key.pem` private and next to `server.js`. It signs updates; without
the matching public key in the launcher an update is refused.

## Cosmetics
`/admin` > Cosmetics: add one, or change any name, price or **Free** box in the
list. Free ones appear in everyone's wardrobe, priced ones only in the store.
A cape picture can be any PNG. To animate, stack 64x32 frames downward.
Animation shows in the launcher only; in game the first frame is worn.
**When updating the server, do not overwrite `public/solace/cosmetics/`**, or your
uploads and price changes are lost.
