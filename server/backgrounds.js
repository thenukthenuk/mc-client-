'use strict';

const fs = require('fs');
const path = require('path');

const IMAGE_EXTENSIONS = new Set(['.png', '.jpg', '.jpeg', '.webp']);
const MIN_INTERVAL_SECONDS = 180;

/**
 * Read the server-controlled wallpaper folder. Files placed directly in this
 * folder become available to the launcher; nested files and dotfiles are
 * ignored. The manifest deliberately only contains same-origin relative paths.
 */
function listBackgrounds(directory) {
  let entries;
  try {
    entries = fs.readdirSync(directory, { withFileTypes: true });
  } catch (error) {
    if (error && error.code === 'ENOENT') return [];
    throw error;
  }
  return entries
    .filter((entry) => entry.isFile() && !entry.name.startsWith('.'))
    .filter((entry) => IMAGE_EXTENSIONS.has(path.extname(entry.name).toLowerCase()))
    .map((entry) => entry.name)
    .sort((a, b) => a.localeCompare(b, undefined, { numeric: true, sensitivity: 'base' }))
    .map((name) => `/${path.basename(directory)}/${encodeURIComponent(name)}`);
}

function backgroundManifest(directory, intervalSeconds = MIN_INTERVAL_SECONDS) {
  const numeric = Number(intervalSeconds);
  const interval = Number.isFinite(numeric)
    ? Math.max(MIN_INTERVAL_SECONDS, Math.min(3600, Math.floor(numeric)))
    : MIN_INTERVAL_SECONDS;
  return { images: listBackgrounds(directory), intervalSeconds: interval };
}

module.exports = { backgroundManifest, listBackgrounds, MIN_INTERVAL_SECONDS };
