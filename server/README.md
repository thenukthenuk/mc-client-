# Solace server

One small Node.js server that gives Solace Client everything it fetches online:

| Path | What it is |
| --- | --- |
| `/solace/tos.json` | Terms and privacy text (built from `content/*.md`) |
| `/legal/terms`, `/legal/privacy` | Same text as readable web pages |
| `/solace/bundles/{stable,nightly}/metadata.json` | Bundle catalog (empty for now) |
| `/solace/versions/metadata.json` | Minecraft versions shown in the picker |
| `/solace/bad-mods.json`, `bad-modpacks.json`, `improvements.json` | Warning lists (empty for now) |
| `/status/index.json` | Service status the app shows |
| `/translations/v1/manifest.json` | Community translations (none yet) |
| `/api/curseforge/v1/mods/search?...` | Server-side CurseForge API proxy (requires `CURSEFORGE_API_KEY`) |
| `/api/backgrounds` | Ordered wallpaper list from `public/images` |
| `/health` | Returns `ok` |

It has no dependencies. It uses about 40 to 60 MB of RAM. It does not log IP addresses.

## Hosted CurseForge key

You can also copy `.env.example` to `.env` next to `server.js` and put the key
there (restart afterwards).

Set `CURSEFORGE_API_KEY` in the server's environment (in Pterodactyl, add it as a
startup variable or server-side environment variable). **Never put the key in
`site.json`, `public/`, a zip file, git, the launcher, or a chat message.**

The launcher sends requests for `/api/curseforge/v1/...` to this server when no
personal key is configured. The server adds the hosted key only when calling
`https://api.curseforge.com`, accepts GET and POST for the API routes the
provider uses, restricts POST bodies to JSON up to 128 KiB, and returns only
CurseForge responses. It never returns the key and ignores client-supplied
`x-api-key` or `Authorization` headers. Direct downloads of mod files still go
to the download URL supplied by CurseForge, not through this API proxy.

Without `CURSEFORGE_API_KEY`, the static server still runs and the proxy returns
503. A personal key entered in the launcher continues to use the direct API.
The proxy is public to anyone who can reach this server. It has a separate
limit of 60 API requests per minute per client by default (override with
`CURSEFORGE_PROXY_RATE_LIMIT`). Set `TRUST_PROXY=true` only when the server is
behind a trusted proxy such as the Cloudflare Tunnel described below, so
Cloudflare supplies the real client IP. Leave it false for direct IP access:
otherwise a caller could spoof the forwarded address and bypass the limit.
Put the server behind HTTPS when a domain is available, and avoid sharing a
high-quota key on an unrestricted public endpoint. Restart the Node server
after deployment and verify:

```sh
npm test
curl -fsS 'http://127.0.0.1:2074/api/curseforge/v1/mods/search?gameId=432&classId=6&pageSize=1'
```

The second command should return JSON containing `"data"`, not the API key.

## Background images

The launcher's Home background is controlled by the files in
`public/images/`. Put `.jpg`, `.jpeg`, `.png` or `.webp` files directly in
that folder; no restart is needed. They are returned in natural filename order
by `GET /api/backgrounds` and the launcher switches image no faster than every
three minutes (180 seconds). `BACKGROUND_INTERVAL_SECONDS` may lengthen the
interval; shorter values are clamped to 180 seconds. Remove a file from the
folder to stop serving it. If the server is unreachable, the launcher uses its
bundled solar-system wallpaper.

Keep uploaded backgrounds appropriate and reasonably sized; they are publicly
served under `/images/`. Do not use names starting with a dot.

## Run it in Pterodactyl

1. Create a server with a **Node.js** egg (Node 18 or newer). Give it a small allocation: 128 MB RAM and 1 GB disk is plenty.
2. Upload this whole folder (or the zip) into the server's files and unzip it so `server.js` is at the top level.
3. Set the startup command to `node server.js`. Pterodactyl passes the port as `SERVER_PORT`, which the server reads automatically.
4. Start it and open the console. You should see `Solace server listening on 0.0.0.0:PORT`.
5. Test from the VPS: `curl http://127.0.0.1:PORT/health` should print `ok`.

To keep it private, make the server owned by a normal (non-admin) user that only you use. Other admins can still see every server in Pterodactyl.

## Put it on the internet (Cloudflare Tunnel)

In Cloudflare Zero Trust, open your tunnel and add a **public hostname**:

- Hostname: `solace.auracloud.dpdns.org` (or whatever you set in `site.json` and in the app)
- Service: `http://127.0.0.1:PORT`

Then `https://solace.auracloud.dpdns.org/health` should print `ok`.

## Edit things

- **Terms and privacy:** edit `content/terms.md` and `content/privacy.md`, then bump `termsVersion` / `privacyVersion` in `site.json` so users must accept again. The server rebuilds on its own within a few seconds. The console warns you if you changed the text but forgot to bump the version.
- **Contact address:** set `contact` in `site.json`. It is a placeholder right now.
- **Status:** edit `public/status/index.json`. Set `aggregate_state` to `operational`, or anything else (for example `downtime`) to show the "services are having issues" message.
- **Minecraft versions:** edit `public/solace/versions/metadata.json`. A cluster `major_version: 21` with an entry `minor_version: 4` means 1.21.4.
- **Bundles:** a bundle is a Modrinth-style `.mrpack` file. Put it under `public/solace/bundles/stable/` and list it in `bundles/stable/metadata.json` like this, where `sha1` is the file's SHA-1:

```json
{ "versions": { "1.21.4": { "fabric": [
  { "path": "/solace/bundles/stable/my-bundle.mrpack", "sha1": "..." }
] } } }
```

**Important:** the legal text is a starting template, not legal advice. Have it reviewed before you launch to many people.
