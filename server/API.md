# Website and Discord bot API

Set in `.env`: `ADMIN_API_KEY` (long random text) and `STORE_URL`. Call the admin
routes only from your website's **backend** or bot, never from browser code, and
always over HTTPS. Send `Authorization: Bearer <ADMIN_API_KEY>`.

| Call | JSON body |
|---|---|
| `POST /api/admin/subscriptions` | `{"username":"Steve","tier":"plus","days":30}` (`plus` or `plusplus`; or `expiresAt` as an ISO date) |
| `DELETE /api/admin/subscriptions` | `{"username":"Steve"}` |
| `POST /api/admin/cosmetics` | `{"username":"Steve","cosmetic":"wings/aura_wings","days":30}` or `"permanent":true` |
| `DELETE /api/admin/cosmetics` | `{"username":"Steve","cosmetic":"wings/aura_wings"}` |
| `GET /api/admin/players` | everyone |
| `DELETE /api/admin/accounts` | `{"username":"Steve"}` frees a friends sign-in claimed by the wrong person |

```bash
curl -X POST https://YOUR-SERVER/api/admin/subscriptions \
  -H "Authorization: Bearer $ADMIN_API_KEY" \
  -d '{"username":"Steve","tier":"plus","days":30}'
```

Buying the same tier again adds days. Switching tier starts from today. When the
time ends the tier and timed cosmetics are removed. Make your payment webhook
ignore repeats, or one payment could add the days twice.

Public: `GET /api/players/Steve`, `GET /api/players?names=Steve,Alex` (tier,
icon, owned, equipped) and `GET /api/cosmetics`.

## Firebase
Messages, subscriptions, grants, friends and offline skins are stored in the
Realtime Database under `solace/`. Offline players have no password: the first PC
to use a name keeps it (`DELETE /api/admin/accounts` frees it). Lock the database
rules, since the server's service account does not need them open:

    { "rules": { ".read": false, ".write": false } }

Run one copy of this server only: it keeps the data in memory. Editing the
database by hand needs a server restart. Cosmetic files are public downloads.
