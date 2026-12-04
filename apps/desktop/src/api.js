// Talks to the Rust side. In a plain browser (`npm run dev:ui`) there is no Tauri, so it shows
// sample data instead; that is only for working on the layout.
import { invoke } from '@tauri-apps/api/core';

const inTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

const now = () => Math.floor(Date.now() / 1000);

const sample = () => ({
  startedAt: now() - 3600,
  running: true,
  wowPath: 'C:\\Program Files (x86)\\World of Warcraft\\_forever_',
  pluginsPath: 'plugins',
  dataPath: '%APPDATA%\\com.harmlessharm.uplink',
  wowRunning: true,
  pullEverySecs: 900,
  waiting: 0,
  lastSentAt: now() - 240,
  lastFetchedAt: now() - 30,
  writtenAt: now() - 30,
  error: null,
  plugins: [
    { id: 'uplink-test', name: 'Uplink Test', version: '0.1.0', sends: true, receives: true, sentAt: now() - 240, sent: 3, accepted: 3, rejected: 0, fetchedAt: now() - 30 },
  ],
});

let sampleLog = [
  'WoW: C:\\Program Files (x86)\\World of Warcraft\\_forever_',
  'plugin uplink-test 0.1.0: sends to https://api.uplink.harmless.tools/v1/plugins/uplink-test/messages',
  'running; fetching replies after every /reload and every 900s',
  'WoW is running',
  'SavedVariables changed',
  'uplink-test: sent 3, accepted 3',
  'wrote Inbound.lua',
].map((text, n) => ({ n, at: now() - 300 + n * 30, text }));

export const getStatus = () => (inTauri ? invoke('status') : Promise.resolve(sample()));
export const getLog = (since) =>
  inTauri ? invoke('log_since', { since }) : Promise.resolve(sampleLog.filter((l) => l.n >= since));
export const syncNow = () => (inTauri ? invoke('sync_now') : Promise.resolve());
export const quit = () => (inTauri ? invoke('quit') : Promise.resolve());
