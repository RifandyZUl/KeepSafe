const path = require('node:path');
const { getDefaultConfig } = require('expo/metro-config');

const config = getDefaultConfig(__dirname);
// Tipe, label, dan format tanggal dipakai bersama dengan web (alias `#lib` di tsconfig.json).
config.watchFolders = [path.resolve(__dirname, '../frontend/src')];
module.exports = config;
