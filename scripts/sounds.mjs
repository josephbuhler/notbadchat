// Makes NotBadChat's own sounds: node scripts/sounds.mjs [folder]. The app holds the results in src-tauri/sounds.
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const RATE = 44100, out = process.argv[2] ?? "src-tauri/sounds";
const hz = (midi) => 440 * 2 ** ((midi - 69) / 12);

/** A struck bar of wood: a clear note, a short bright knock on top, and a body one octave down. */
function strike(t, f, long) {
  const fall = (s) => Math.exp(-t / s);
  const knock = 1.6 * fall(0.035) * Math.sin(2 * Math.PI * f * 4 * t);
  return Math.min(1, t / 0.003) * (0.8 * fall(long) * Math.sin(2 * Math.PI * f * t + knock) + 0.35 * fall(long * 0.7) * Math.sin(Math.PI * f * t) + 0.12 * fall(long * 0.3) * Math.sin(6 * Math.PI * f * t));
}

/** Notes are [when, pitch, loudness]. Two quiet echoes give it a room. */
function make(name, secs, notes, { peak = 0.6, long = 0.28 } = {}) {
  const n = Math.round(secs * RATE), dry = new Float64Array(n), wet = new Float64Array(n);
  for (const [at, midi, loud] of notes) {
    const from = Math.round(at * RATE), f = hz(midi);
    for (let i = from; i < n; i++) dry[i] += loud * strike((i - from) / RATE, f, long);
  }
  for (let i = 0; i < n; i++) wet[i] = dry[i] + 0.22 * (dry[i - 5733] ?? 0) + 0.1 * (dry[i - 11466] ?? 0);
  const top = wet.reduce((m, v) => Math.max(m, Math.abs(v)), 0), end = 0.03 * RATE;
  const b = Buffer.alloc(44 + n * 2);
  b.write("RIFF", 0); b.writeUInt32LE(36 + n * 2, 4); b.write("WAVEfmt ", 8); b.writeUInt32LE(16, 16); b.writeUInt16LE(1, 20); b.writeUInt16LE(1, 22);
  b.writeUInt32LE(RATE, 24); b.writeUInt32LE(RATE * 2, 28); b.writeUInt16LE(2, 32); b.writeUInt16LE(16, 34); b.write("data", 36); b.writeUInt32LE(n * 2, 40);
  // The last moment fades out, so a repeat never clicks.
  for (let i = 0; i < n; i++) b.writeInt16LE(Math.round((wet[i] / top) * peak * Math.min(1, (n - 1 - i) / end) * 32767), 44 + i * 2);
  writeFileSync(join(out, `${name}.wav`), b);
}

mkdirSync(out, { recursive: true });
// Someone calls: a low voice asks, a high voice answers, like the two bubbles of the logo.
const ask = (t) => [[t, 57, 1], [t + 0.14, 64, 0.8], [t + 0.28, 57, 0.7], [t + 0.42, 67, 1]];
const reply = (t) => [[t, 76, 0.8], [t + 0.14, 74, 0.6], [t + 0.28, 76, 0.7], [t + 0.42, 81, 0.9]];
make("ring", 3, [...ask(0), ...reply(0.7)]);
// You call: the low voice alone, quiet and slow.
make("calling", 3, [[0, 57, 1], [0.28, 64, 0.8]], { peak: 0.25, long: 0.4 });
// A message: one short question and answer.
make("message", 0.7, [[0, 69, 0.8], [0.09, 76, 1]], { peak: 0.45, long: 0.12 });
