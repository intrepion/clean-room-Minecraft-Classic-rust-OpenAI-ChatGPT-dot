// Original short cues: brittle filtered grit for breaking, a rounded tap for placing.
const RATE = 16000;

function renderCue(context, placing) {
  const duration = placing ? 0.074 : 0.103;
  const sound = context.createBuffer(1, Math.ceil(RATE * duration), RATE);
  const wave = sound.getChannelData(0);
  let noise = 0x36efd45a, last = 0;
  for (let i = 0; i < wave.length; i++) {
    const t = i / RATE;
    noise ^= noise << 13;
    noise ^= noise >>> 17;
    noise ^= noise << 5;
    const raw = (noise >>> 0) / 2147483648 - 1;
    last += (raw - last) * (placing ? 0.18 : 0.55);
    const pitch = placing ? 203 : 109;
    const ring = Math.sin(2 * Math.PI * t * (pitch - 400 * t));
    const envelope = Math.min(t / 0.004, 1) * Math.max(1 - t / duration, 0) ** 3;
    wave[i] = envelope * (placing ? 0.12 * ring + 0.045 * last : 0.045 * ring + 0.115 * last);
  }
  return sound;
}

export function editAudio(initiallyEnabled = true) {
  let context, bus, enabled = initiallyEnabled;
  const cues = [];
  let voices = 0;
  function unlock() {
    if (!enabled || !globalThis.AudioContext) return;
    try {
      if (!context) {
        context = new AudioContext();
        bus = context.createGain();
        bus.connect(context.destination);
      }
      if (context.state === 'suspended') void context.resume().catch(() => {});
    } catch { /* Audio must not stop gameplay. */ }
  }
  return {
    unlock,
    toggle() {
      enabled = !enabled;
      if (enabled) unlock();
      if (bus) bus.gain.value = Number(enabled);
      return enabled;
    },
    play(action) {
      if (!enabled || context?.state !== 'running' || voices >= 4) return;
      try {
        const source = context.createBufferSource();
        source.buffer = cues[action] ??= renderCue(context, action === 1);
        source.connect(bus);
        source.onended = () => { voices--; source.disconnect(); };
        source.start();
        voices++;
      } catch { /* A rejected audio operation must not lose the edit. */ }
    },
  };
}
