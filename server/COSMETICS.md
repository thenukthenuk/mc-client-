# Making cosmetics

One folder each, under `public/solace/cosmetics/<category>/<id>/` (lower case,
`_` or `-`):

    wings/aura_wings/
      metadata.json   required
      texture.png     the picture
      model.json      Bedrock geometry (not needed for capes and emotes)
      animation.json  optional (required for emotes)

`metadata.json`: `{"name":"Aura Wings","price":"$2.99","free":false,"tiers":["plus"]}`
`free` gives it to everyone; `tiers` includes it with a subscription (`plusplus`
also gets everything marked `plus`). `price` lists it in the store.

## Model (Blockbench)
1. New > **Bedrock Entity** model (box UV).
2. Build around a player, in pixels: feet at Y=0, legs 0-12, body 12-24, head
   24-32. The front faces North (-Z), so back items go at Z=+2 or more. The
   player's right arm is at negative X.
3. Group cubes into bones and set each pivot where it should turn.
4. File > Export > Export Bedrock Geometry, save as `model.json`. Save the
   texture as `texture.png`.
5. Animate in the Animate tab, set it to loop, export as `animation.json`.

## Where it goes
The folder name picks the attachment: `hats` and `glasses` (head), `wings`,
`backpacks`, `tails` (back), `boots` (legs), `shoulders`, `lefthand`,
`righthand`. To follow a limb, name the parent bone like the player's: `head`,
`body`, `rightArm`, `leftArm`, `rightLeg`, `leftLeg`.
Tested in the wardrobe: capes, the hat, the wings. Test the others as you make
them.

**Capes:** only `texture.png`, the normal 64x32 cape layout.
**Emotes:** only `animation.json`, moving the player bones above. Its animation
name must equal the folder name.

Copy `hats/star_top_hat` or `wings/aura_wings` to start. New folders appear
without restarting the server.

## In game
These show in the launcher's wardrobe. Seeing cosmetics and the tab-list icons
(`public/solace/icons/`) inside Minecraft needs a mod, which is not made yet.
