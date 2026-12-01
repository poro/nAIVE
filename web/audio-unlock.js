// Browsers keep audio suspended until the player interacts with the page,
// and the engine creates its audio context before that. This runs before the
// engine's module loads (which captures the AudioContext constructor), records
// every audio context created, and resumes them on the first key press, click
// or touch.
(() => {
  const audioContexts = [];
  for (const name of ['AudioContext', 'webkitAudioContext']) {
    const Base = window[name];
    if (!Base) continue;
    window[name] = class extends Base {
      constructor(...args) {
        super(...args);
        audioContexts.push(this);
      }
    };
  }
  const resume = () =>
    audioContexts.forEach((ctx) => ctx.state !== 'running' && ctx.resume());
  for (const type of ['keydown', 'pointerdown', 'touchend']) {
    window.addEventListener(type, resume, { capture: true });
  }
  window.naiveAudioState = () => audioContexts.map((ctx) => ctx.state);
})();
