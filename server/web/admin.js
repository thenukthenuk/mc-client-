'use strict';
const $ = (id) => document.getElementById(id);
const titles = {
  dashboard: ['Dashboard', 'Your client content at a glance.'],
  cosmetics: ['Cosmetics', 'Add, change and remove cosmetics.'],
  updates: ['Client updates', 'Publish a build; launchers install it on next start.'],
  history: ['Upload history', 'Recent administration activity.'],
};
let key = sessionStorage.getItem('adminKey') || '';
const say = (text) => { $('message').textContent = text; };

function showPage(name) {
  document.querySelectorAll('.page').forEach((p) => p.classList.toggle('active', p.id === name));
  document.querySelectorAll('.nav button').forEach((b) => b.classList.toggle('active', b.dataset.page === name));
  [$('page-title').textContent, $('page-subtitle').textContent] = titles[name];
}
document.querySelectorAll('.nav button').forEach((b) => b.addEventListener('click', () => showPage(b.dataset.page)));
document.querySelectorAll('[data-open]').forEach((b) => b.addEventListener('click', () => showPage(b.dataset.open)));

async function call(method, url, body) {
  const response = await fetch(url, { method, headers: { Authorization: `Bearer ${key}` }, body });
  const reply = await response.json().catch(() => ({}));
  if (!response.ok) throw new Error(reply.error || `HTTP ${response.status}`);
  return reply;
}

function list(id, items, text, remove) {
  const box = $(id);
  box.textContent = items.length ? '' : 'Nothing here yet.';
  box.className = items.length ? '' : 'empty';
  for (const item of items) {
    const row = document.createElement('div');
    row.className = 'row';
    const label = document.createElement('span');
    label.textContent = text(item);
    row.append(label);
    if (remove) {
      const button = document.createElement('button');
      button.className = 'btn ghost';
      button.type = 'button';
      button.textContent = 'Remove';
      button.onclick = () => confirm(`Remove ${text(item)}?`) && run(async () => { await remove(item); await refresh(); });
      row.append(button);
    }
    box.append(row);
  }
}

async function thumbnail(canvas, item) {
  const json = (url) => (url ? fetch(url).then((r) => r.json()).catch(() => null) : null);
  const [skin, texture, model, animation] = await Promise.all([Preview.picture('/web/steve.png'), Preview.picture(item.texture), json(item.model), json(item.animation)]);
  Preview.draw(canvas, skin, { category: item.category, texture, model, animation }, Preview.facing(item.category));
}

// Every cosmetic with its name, price and free box, editable in place
function cosmeticList(items) {
  const box = $('cos-list');
  box.textContent = items.length ? '' : 'Nothing here yet.';
  box.className = items.length ? '' : 'empty';
  for (const item of items) {
    const row = document.createElement('div');
    row.className = 'row edit';
    const add = (tag, props) => row.appendChild(Object.assign(document.createElement(tag), props));
    thumbnail(add('canvas', { className: 'thumb', width: 132, height: 176 }), item);
    add('span', { className: 'kind', textContent: item.category + (item.frames ? ' · animated' : '') });
    const name = add('input', { value: item.name, ariaLabel: 'Name' });
    const price = add('input', { value: item.price || '', placeholder: 'Price', className: 'price', ariaLabel: 'Price', disabled: item.free });
    const label = add('label', { className: 'check' });
    const free = label.appendChild(Object.assign(document.createElement('input'), { type: 'checkbox', checked: item.free }));
    label.append(' Free');
    free.onchange = () => { price.disabled = free.checked; };
    add('button', { type: 'button', className: 'btn', textContent: 'Save' }).onclick = () => run(async () => {
      await call('PATCH', '/api/admin/cosmetic-files', JSON.stringify({ id: item.id, name: name.value, price: price.value, free: free.checked }));
      await refresh();
      say(`Saved ${name.value}.`);
    });
    add('button', { type: 'button', className: 'btn ghost', textContent: 'Remove' }).onclick = () => confirm(`Remove ${item.name}?`) && run(async () => {
      await call('DELETE', `/api/admin/cosmetic-files?id=${encodeURIComponent(item.id)}`);
      await refresh();
    });
  }
}

// Feathered wings on the elytra part of a cape, coloured from its front
function wings(c, top, s, phase) {
  const face = c.getImageData(s, top + s, 10 * s, 16 * s).data;
  const colors = [];
  for (let i = 0; i < face.length; i += 4 * s) if (face[i + 3]) colors.push([face[i], face[i + 1], face[i + 2]]);
  if (!colors.length) colors.push([60, 60, 80]);
  const base = [0, 1, 2].map((k) => colors.map((p) => p[k]).sort((a, b) => a - b)[colors.length >> 1]);
  const pop = (p) => (Math.max(...p) - Math.min(...p)) + Math.max(...p) * 0.35;
  let accent = colors.reduce((a, b) => (pop(b) > pop(a) ? b : a));
  if (accent.reduce((sum, v, k) => sum + Math.abs(v - base[k]), 0) < 90) accent = base.map((v) => Math.min(255, v * 1.9 + 60));
  const mix = (a, b, t) => a.map((v, k) => v + (b[k] - v) * Math.max(0, Math.min(1, t)));
  const dot = (x, y, color) => { c.fillStyle = `rgb(${color.map(Math.round)})`; c.fillRect((22 + x) * s, top + y * s, s, s); };
  c.clearRect(22 * s, top, 24 * s, 22 * s);
  const reach = [20, 20, 19, 18, 16, 15, 13, 11, 9, 7];
  const dark = mix(base, [0, 0, 0], 0.55);
  for (let x = 0; x < 10; x++) {
    for (let y = 0; y < reach[x]; y++) {
      let color = mix(base, dark, y / 22 + x / 26);
      if ((y + x * 2) % 5 === 0 && x > 2) color = mix(color, [0, 0, 0], 0.35);
      if (x === 0 || (x === 1 && y < 9)) color = mix(accent, [255, 255, 255], 0.15);
      if (y >= reach[x] - 2) color = mix(accent, [255, 255, 255], y === reach[x] - 1 ? 0.35 : 0);
      if (y < 2) color = mix(accent, base, y / 2 + 0.2);
      if (phase !== null) {
        const d = ((((y + x * 0.7) / 24 - phase) % 1) + 1) % 1;
        if (d < 0.18) color = mix(color, [255, 255, 255], 0.6 * (1 - d / 0.18));
      }
      dot(14 + x, 2 + y, color);
      dot(11 - x, 2 + y, color);
    }
  }
  const edge = mix(accent, base, 0.35);
  for (let y = 2; y < 22; y++) { dot(12, y, edge); dot(13, y, edge); }
  for (let x = 2; x < 12; x++) { dot(x, 0, edge); dot(x, 1, edge); }
}

// Turns whatever picture was chosen for a cape into the files the launcher reads
async function capeFiles(file) {
  const picture = await createImageBitmap(file);
  const { width, height } = picture;
  const canvas = document.createElement('canvas');
  const draw = (w, h, paint) => {
    canvas.width = w;
    canvas.height = h;
    const context = canvas.getContext('2d');
    context.imageSmoothingEnabled = false;
    paint(context);
    return canvas.toDataURL('image/png').split(',')[1];
  };
  // A ready-made cape layout, possibly with more frames stacked below it
  if (width % 64 === 0 && height % (width / 2) === 0) {
    const count = height / (width / 2);
    const paintWings = (c) => {
      c.drawImage(picture, 0, 0);
      for (let i = 0; i < count; i++) wings(c, i * (width / 2), width / 64, count > 1 ? i / count : null);
    };
    const all = draw(width, height, paintWings);
    if (count === 1) return { texture: all, frames: null };
    return { texture: draw(width, width / 2, paintWings), frames: all };
  }
  // Any other picture becomes the front and back of the cape
  return {
    texture: draw(512, 256, (c) => {
      const scale = Math.max(80 / width, 128 / height);
      const [w, h] = [80 / scale, 128 / scale];
      c.fillStyle = '#16161c';
      c.fillRect(0, 0, 176, 136);
      c.fillRect(176, 0, 192, 176);
      for (const x of [8, 96]) c.drawImage(picture, (width - w) / 2, (height - h) / 2, w, h, x, 8, 80, 128);
      wings(c, 0, 8, null);
    }),
    frames: null,
  };
}

async function refresh() {
  const data = await call('GET', '/api/admin/stats');
  $('count-cosmetics').textContent = data.cosmetics.length;
  $('count-releases').textContent = data.releases.length;
  $('count-history').textContent = data.history.length;
  cosmeticList(data.cosmetics);
  list('rel-list', data.releases, (r) => `${r.version} · ${r.os} ${r.arch} · ${(r.size / 1048576).toFixed(1)} MB`, (r) => call('DELETE', `/api/admin/releases?file=${encodeURIComponent(r.file)}`));
  list('history-list', data.history, (h) => `${new Date(h.at).toLocaleString()} · ${h.action}`);
}

async function run(task) {
  try { await task(); } catch (error) { say(`Failed: ${error.message.replaceAll('_', ' ')}`); }
}

$('connect').addEventListener('click', () => run(async () => {
  if ($('key').value) key = $('key').value;
  await refresh();
  sessionStorage.setItem('adminKey', key);
  $('key').value = '';
  say('Connected.');
}));

const base64 = (file) => new Promise((done, reject) => {
  const reader = new FileReader();
  reader.onload = () => done(reader.result.split(',')[1]);
  reader.onerror = () => reject(new Error('cannot read file'));
  reader.readAsDataURL(file);
});

// Only show the file boxes the chosen kind needs
function fields() {
  const type = $('cos-type').value;
  const show = (id, visible) => { $(id).closest('.field').hidden = !visible; };
  show('cos-texture', type !== 'emotes');
  show('cos-model', type !== 'capes' && type !== 'emotes');
  show('cos-animation', type !== 'capes');
  document.querySelector('label[for=cos-texture]').textContent = type === 'capes' ? 'Cape image (any PNG; stack frames downward to animate)' : 'texture.png';
  document.querySelector('label[for=cos-animation]').textContent = type === 'emotes' ? 'animation.json' : 'animation.json (optional)';
}
$('cos-type').addEventListener('change', fields);
$('cos-form').addEventListener('reset', () => setTimeout(fields));
fields();

let pending = null;
let spin = null;
const closeModal = () => { $('modal').hidden = true; pending = null; };
$('edit').addEventListener('click', closeModal);

async function openPreview(payload) {
  const type = payload.category;
  const item = {
    category: type,
    texture: await Preview.picture(payload.texture && `data:image/png;base64,${payload.texture}`),
    model: payload.model ? JSON.parse(payload.model) : null,
    animation: payload.animation ? JSON.parse(payload.animation) : null,
  };
  if (type === 'capes' && !item.texture) throw new Error('choose a cape image');
  if (type === 'emotes' && !item.animation) throw new Error('choose the animation.json');
  if (type !== 'capes' && type !== 'emotes' && (!item.texture || !item.model)) throw new Error('choose texture.png and model.json');
  const skin = await Preview.picture('/web/steve.png');
  const canvas = $('modal-canvas');
  let yaw = Preview.facing(type);
  const paint = () => Preview.draw(canvas, skin, item, yaw);
  canvas.onpointerdown = (e) => { spin = { x: e.clientX, yaw }; canvas.setPointerCapture(e.pointerId); };
  canvas.onpointermove = (e) => { if (spin) { yaw = spin.yaw + (e.clientX - spin.x) / 60; paint(); } };
  canvas.onpointerup = () => { spin = null; };
  $('modal-title').textContent = payload.name || payload.id;
  pending = payload;
  $('modal').hidden = false;
  paint();
}

$('confirm').addEventListener('click', () => run(async () => {
  if (!pending) return;
  const payload = pending;
  closeModal();
  say('Uploading...');
  await call('POST', '/api/admin/cosmetic-files', JSON.stringify(payload));
  $('cos-form').reset();
  await refresh();
  say('Published. Launchers see it the next time the wardrobe or store opens.');
}));

$('cos-form').addEventListener('submit', (event) => {
  event.preventDefault();
  run(async () => {
    const file = (id) => $(id).files[0];
    const access = $('cos-access').value;
    const slug = (text) => text.trim().toLowerCase().replace(/[^a-z0-9_-]+/g, '_').replace(/^_+|_+$/g, '');
    const type = $('cos-type').value;
    let texture = type !== 'emotes' && file('cos-texture') ? await base64(file('cos-texture')) : null;
    let frames = null;
    if (type === 'capes' && file('cos-texture')) ({ texture, frames } = await capeFiles(file('cos-texture')));
    const id = slug($('cos-id').value || $('cos-name').value);
    if (!id) throw new Error('give it a name');
    await openPreview({
      name: $('cos-name').value,
      id,
      category: type,
      price: access === 'paid' ? $('cos-price').value : '',
      free: access === 'free',
      tiers: access === 'plus' || access === 'plusplus' ? [access] : [],
      texture,
      frames,
      model: type !== 'capes' && type !== 'emotes' && file('cos-model') ? await file('cos-model').text() : null,
      animation: type !== 'capes' && file('cos-animation') ? await file('cos-animation').text() : null,
    });
  });
});

$('rel-form').addEventListener('submit', (event) => {
  event.preventDefault();
  run(async () => {
    const file = $('update-file').files[0];
    if (!file) throw new Error('choose a file');
    const query = new URLSearchParams({ os: $('os').value, arch: $('arch').value, version: $('client-version').value.trim(), notes: $('update-notes').value });
    say('Uploading the build, keep this page open...');
    await call('POST', `/api/admin/releases?${query}`, file);
    $('rel-form').reset();
    await refresh();
    say('Update published.');
  });
});

if (key) run(async () => { await refresh(); say('Connected.'); });
