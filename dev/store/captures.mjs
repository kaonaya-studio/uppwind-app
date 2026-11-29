// Uppwind Link, captures pour la fiche du Microsoft Store (29 nov. 2026) : les pages de --ui-preview (un faux compagnon,
// des etats d'exemple) en Chrome headless MUET, a 1366 x 768 (le minimum de Partner Center pour un ordinateur).
//   uppwind-companion.exe --ui-preview <dossier>      (la compilation store : --features store)
//   node captures.mjs <dossier des pages> <dossier des PNG>
import { spawn } from 'node:child_process';
import { mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const [SRC, OUT] = process.argv.slice(2);
const PAGES = ['wizard-1-welcome', 'wizard-2-daws', 'wizard-6-done', 'status', 'status-armed', 'status-settings'];
const PROFILE = 'E:/tmp/chrome-profiles/store-captures', CDP = 9882;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
mkdirSync(OUT, { recursive: true });
rmSync(PROFILE, { recursive: true, force: true });
const chrome = spawn('C:/Program Files/Google/Chrome/Application/chrome.exe', ['--headless=new', '--mute-audio', `--remote-debugging-port=${CDP}`, `--user-data-dir=${PROFILE}`, '--no-first-run', '--hide-scrollbars', '--allow-file-access-from-files', 'about:blank'], { stdio: 'ignore' });
let t = null;
for (let i = 0; i < 80 && !t; i++) { try { t = (await (await fetch(`http://127.0.0.1:${CDP}/json/list`)).json()).find((x) => x.type === 'page'); } catch { /* */ } await sleep(250); }
const ws = new WebSocket(t.webSocketDebuggerUrl);
await new Promise((r) => ws.addEventListener('open', r));
let id = 0; const wait = new Map();
ws.addEventListener('message', (e) => { const m = JSON.parse(e.data); if (m.id && wait.has(m.id)) { wait.get(m.id)(m); wait.delete(m.id); } });
const cmd = (method, params = {}) => new Promise((r) => { const i = ++id; wait.set(i, r); ws.send(JSON.stringify({ id: i, method, params })); });
await cmd('Page.enable');
await cmd('Emulation.setDeviceMetricsOverride', { width: 1366, height: 768, deviceScaleFactor: 1, mobile: false });
for (const p of PAGES) {
    await cmd('Page.navigate', { url: pathToFileURL(path.join(SRC, p + '.html')).href });
    await sleep(1500);
    const r = await cmd('Page.captureScreenshot', { format: 'png' });
    writeFileSync(path.join(OUT, p + '.png'), Buffer.from(r.result.data, 'base64'));
    console.log('ok', p);
}
ws.close(); chrome.kill(); await sleep(800);
rmSync(PROFILE, { recursive: true, force: true });
