'use strict';
// A small block renderer: a player wearing one cosmetic, drawn on a canvas.
// Orthographic, so every face is a parallelogram drawImage can fill exactly.

const Preview = (() => {
  const picture = (src) => new Promise((done) => {
    if (!src) return done(null);
    const img = new Image();
    img.onload = () => done(img);
    img.onerror = () => done(null);
    img.src = src;
  });

  // Each face: top-left, top-right, bottom-left corners as 0/1 of the box
  const CORNERS = {
    north: [[0, 1, 0], [1, 1, 0], [0, 0, 0]],
    south: [[1, 1, 1], [0, 1, 1], [1, 0, 1]],
    west: [[0, 1, 1], [0, 1, 0], [0, 0, 1]],
    east: [[1, 1, 0], [1, 1, 1], [1, 0, 0]],
    up: [[0, 1, 1], [1, 1, 1], [0, 1, 0]],
    down: [[0, 0, 0], [1, 0, 0], [0, 0, 1]],
  };

  // The standard skin layout of a box whose texture starts at u,v
  const boxUv = (u, v, w, h, d) => ({
    west: [u, v + d, d, h], north: [u + d, v + d, w, h], east: [u + d + w, v + d, d, h],
    south: [u + d + w + d, v + d, w, h], up: [u + d, v, w, d], down: [u + d + w, v, w, d],
  });

  function part(name, origin, size, u, v, pivot) {
    return { name, origin, size, uv: boxUv(u, v, ...size), pivot };
  }

  const PLAYER = [
    part('head', [-4, 24, -4], [8, 8, 8], 0, 0, [0, 24, 0]),
    part('body', [-4, 12, -2], [8, 12, 4], 16, 16, [0, 24, 0]),
    part('rightArm', [-8, 12, -2], [4, 12, 4], 40, 16, [-5, 22, 0]),
    part('leftArm', [4, 12, -2], [4, 12, 4], 32, 48, [5, 22, 0]),
    part('rightLeg', [-4, 0, -2], [4, 12, 4], 0, 16, [-2, 12, 0]),
    part('leftLeg', [0, 0, -2], [4, 12, 4], 16, 48, [2, 12, 0]),
  ];

  function cosmeticBoxes(model, texture) {
    const geometry = model?.['minecraft:geometry']?.[0];
    if (!geometry) return [];
    const scale = [texture.width / (geometry.description.texture_width || 64), texture.height / (geometry.description.texture_height || 64)];
    const out = [];
    for (const bone of geometry.bones || []) {
      for (const cube of bone.cubes || []) {
        const uv = {};
        const source = Array.isArray(cube.uv) ? boxUv(...cube.uv, ...cube.size.map(Math.floor)) : null;
        for (const face of Object.keys(CORNERS)) {
          const f = source ? source[face] : cube.uv?.[face] && [...cube.uv[face].uv, ...cube.uv[face].uv_size];
          if (f) uv[face] = [f[0] * scale[0], f[1] * scale[1], f[2] * scale[0], f[3] * scale[1]];
        }
        out.push({ origin: cube.origin, size: cube.size, uv, texture });
      }
    }
    return out;
  }

  // Emotes: the pose halfway through each bone's keyframes
  function pose(animation) {
    const clip = animation && Object.values(animation.animations || {})[0];
    const out = {};
    for (const [bone, track] of Object.entries(clip?.bones || {})) {
      const keys = Object.keys(track.rotation || {}).sort((a, b) => a - b);
      if (keys.length) out[bone] = track.rotation[keys[Math.floor((keys.length - 1) / 2)]];
    }
    return out;
  }

  function turn([x, y, z], [rx, ry, rz], [px, py, pz]) {
    x -= px; y -= py; z -= pz;
    let a = (-rx * Math.PI) / 180;
    [y, z] = [y * Math.cos(a) - z * Math.sin(a), y * Math.sin(a) + z * Math.cos(a)];
    a = (-rz * Math.PI) / 180;
    [x, y] = [x * Math.cos(a) - y * Math.sin(a), x * Math.sin(a) + y * Math.cos(a)];
    return [x + px, y + py, z + pz];
  }

  /** item: { category, model, texture, animation } as loaded objects and images */
  function draw(canvas, skin, item, yaw) {
    const ctx = canvas.getContext('2d');
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    ctx.imageSmoothingEnabled = false;
    const unit = canvas.height / 48;
    const angles = pose(item.animation);
    const boxes = PLAYER.map((p) => ({ ...p, texture: skin, rotation: angles[p.name] }));
    if (item.category === 'capes' && item.texture) {
      const s = item.texture.width / 64;
      // Seen from behind, the painted front of the cape faces outward
      boxes.push({ origin: [-5, 8, 2.2], size: [10, 16, 1], texture: item.texture, uv: { south: [s, s, 10 * s, 16 * s], north: [12 * s, s, 10 * s, 16 * s] } });
    } else if (item.texture && item.model) {
      boxes.push(...cosmeticBoxes(item.model, item.texture));
    }

    const cos = Math.cos(yaw);
    const sin = Math.sin(yaw);
    const project = ([x, y, z]) => {
      const vx = x * cos + z * sin;
      const vz = -x * sin + z * cos;
      return [canvas.width / 2 + vx * unit, canvas.height - (y + 6 + vz * 0.12) * unit, vz];
    };
    const faces = [];
    for (const box of boxes) {
      for (const [face, [tl, tr, bl]] of Object.entries(CORNERS)) {
        const source = box.uv[face];
        if (!source || !box.texture) continue;
        const corner = (c) => {
          let p = box.origin.map((o, i) => o + c[i] * box.size[i]);
          if (box.rotation) p = turn(p, box.rotation, box.pivot);
          return project(p);
        };
        const [a, b, d] = [corner(tl), corner(tr), corner(bl)];
        // Faces turned away wind the other way round
        if ((b[0] - a[0]) * (d[1] - a[1]) - (b[1] - a[1]) * (d[0] - a[0]) <= 0) continue;
        faces.push({ a, b, d, source, texture: box.texture, depth: (b[2] + d[2]) / 2 });
      }
    }
    faces.sort((p, q) => q.depth - p.depth);
    for (const { a, b, d, source: [u, v, w, h], texture } of faces) {
      if (!w || !h) continue;
      ctx.setTransform((b[0] - a[0]) / w, (b[1] - a[1]) / w, (d[0] - a[0]) / h, (d[1] - a[1]) / h, a[0], a[1]);
      ctx.drawImage(texture, u, v, w, h, 0, 0, w + 0.04, h + 0.04);
    }
  }

  const FRONT = 0.45;
  const facing = (category) => (['capes', 'wings', 'backpacks', 'tails'].includes(category) ? Math.PI + FRONT : FRONT);
  return { draw, picture, facing };
})();

if (typeof module !== 'undefined') module.exports = Preview;
