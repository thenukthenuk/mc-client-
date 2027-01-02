# What changed in this build

- Startup: logo flash with a violet glow.
- Window buttons: Windows-style minimize, maximize, close.
- First run: language, welcome, folder, terms, copy files, account.
  Bundles, mods, appearance and "all set" steps are removed.
- Account: Microsoft, Discord link, or offline with a Steve/Alex preview.
- Discord Rich Presence uses app id 1586651330846531617.
- Background: server `public/images`, else the built-in solar system. Parallax removed.
- Versions: only what you create or what exists in `.minecraft/versions`.
  Unused catalog tiles with no files are removed on start.
- Covers: your upload, else Mojang art, else the gray picture.
- Windows installer always creates a desktop shortcut; the bare exe is no longer published.

## Deploying
Push to GitHub, run the nightly workflow, install the `*-setup.exe`.
Redeploy `server/` and put pictures in `server/public/images/`.

## Second round
- Discord images: `assets/branding/rpc.png`. App/taskbar/shortcut icons: the flat logo.
- Default background: your blue night picture. New-instance panel: your Minecraft art.
- Loader picker shows logo and name only; loader icons have no backing box.
- Solace Client type offers every release Fabric supports (plus listed legacy builds).
- Solace Client instances get Sodium, Lithium and FerriteCore on first launch.
- Launch turns into Cancel while preparing. Home row is ordered by playtime.

## Third round
- Installed versions are identified from their files, so folders like `Fabric 1.21.11` show the right loader. Wrong tiles from the last build are removed on start.
- Rounder app icon; the setup .exe now uses it too.
- Download toast stays one height. Changing instance in Explore shows "Back to Home".
- Explore cards: Uninstall, and Update when an update is known.
- Livelier first-run screens; offline name previews the game's default skin as you type.
- Wardrobe shows the 3D room.

## Fourth round
- Firebase: server-only access. Messages, subscriptions, friends, offline skins in the Realtime Database; offline names protected by Firebase email/password.
- People icon opens friends and chat. Store is in the top bar. Wardrobe has icon tabs, picture cards, Equip, per-account outfits, skin upload with name and arm style.
- Skins apply to Microsoft accounts; offline skins show to Solace players in modded versions (CustomSkinLoader is added automatically).
- New instance starts at the name step.
