// Fetch a game's files, hand them to the engine, and start it.
//
// ?game=<folder> picks the game (default "game"); the folder holds the game's
// files plus files.json, which `naive build --target web` and
// scripts/stage-web-game.sh write: {"name", "files": [paths]}. ?scene=<path>
// and ?pipeline=<path> override naive.yaml's defaults.
import init, { add_file, run_game, version } from './pkg/naive_web.js';

const statusEl = document.getElementById('status');
const log = (msg, cls = '') => {
  const line = document.createElement('div');
  if (cls) line.className = cls;
  line.textContent = msg;
  statusEl.appendChild(line);
};

(async () => {
  statusEl.textContent = '';
  if (!('gpu' in navigator)) {
    log('WebGPU is not available in this browser. Try Chrome or Edge 113+, or Safari 26+.', 'err');
    return;
  }
  const params = new URLSearchParams(location.search);
  const game = params.get('game') || 'game';
  try {
    await init();
    log(`nAIVE web v${version()} loaded`, 'ok');
    const manifest = await (await fetch(`${game}/files.json`)).json();
    const files = Array.isArray(manifest) ? manifest : manifest.files;
    if (manifest.name) {
      document.title = manifest.name;
      document.getElementById('game-name').textContent = manifest.name;
      document.getElementById('made-with').textContent = `made with nAIVE ${version()}`;
    }
    let bytes = 0;
    const queue = [...files];
    // A few at a time, retrying a dropped connection: simple static servers
    // drop some under a burst.
    const download = async path => {
      for (let attempt = 1; ; attempt++) {
        try {
          const response = await fetch(`${game}/${path}`);
          if (!response.ok) throw new Error(`${path}: HTTP ${response.status}`);
          return new Uint8Array(await response.arrayBuffer());
        } catch (err) {
          if (attempt === 3 || err.message?.includes('HTTP')) throw err;
          await new Promise(resolve => setTimeout(resolve, 200 * attempt));
        }
      }
    };
    await Promise.all(Array.from({ length: 6 }, async () => {
      for (let path; (path = queue.shift()) !== undefined;) {
        const data = await download(path);
        bytes += data.length;
        add_file(path, data);
      }
    }));
    log(`${files.length} game files (${(bytes / 1024).toFixed(0)} KB) loaded`, 'ok');
    run_game(params.get('scene'), params.get('pipeline'));
    // Focus for the keyboard without scrolling the page to the canvas.
    document.getElementById('naive-canvas').focus({ preventScroll: true });
    log('running', 'ok');
    window.naiveStarted = true;
  } catch (err) {
    log(`error: ${err?.message || err}`, 'err');
    console.error(err);
    window.naiveError = String(err?.message || err);
  }
})();
