// Draws the installer's pictures as BMP files. No dependencies, so the installer build can run it by itself.
// Windows shows them pixel for pixel, so there is one set for each screen scale, named by scale in quarters: 4 is 100%, 6 is 150%.
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const out = process.argv[2];
export const BG = "#111111", WHITE = "#f4f4f4";
// The sign-in screen's colors, in ui/src.
export const COLORS = ["#ff9ecb", "#bda6ff", "#ffd23f", "#74e0ae", "#8fc7ff", "#cdea55", "#62dbe6"];
const SCALES = [4, 5, 6, 7, 8, 10, 12];
const BUBBLE = 216, PILL_H = 48, PILL_PAD = 6, PILLS = { short: 168, long: 248 };

const rgb = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
const inBox = (x, y, a, b) => x >= a && x < b && y >= a && y < b;
/** A circle with one square corner, in a unit box. */
const bubble = (corner) => (x, y) => inBox(x, y, 0, 1) && ((x - 0.5) ** 2 + (y - 0.5) ** 2 < 0.25 || (corner === "end" ? x >= 0.5 && y >= 0.5 : x < 0.5 && y < 0.5));
const me = bubble("end"), friend = bubble("start");
const ring = (x, y) => friend(x, y) && !friend((x - 0.25) * 2, (y - 0.25) * 2);

function bmp(w, h, inside, color) {
  const [bg, fg] = [rgb(BG), rgb(color)], N = 4, stride = (w * 3 + 3) & ~3;
  const b = Buffer.alloc(54 + stride * h);
  b.write("BM"); b.writeUInt32LE(b.length, 2); b.writeUInt32LE(54, 10); b.writeUInt32LE(40, 14);
  b.writeInt32LE(w, 18); b.writeInt32LE(h, 22); b.writeUInt16LE(1, 26); b.writeUInt16LE(24, 28);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    let n = 0;
    for (let j = 0; j < N; j++) for (let i = 0; i < N; i++) n += inside(x + (i + 0.5) / N, y + (j + 0.5) / N) ? 1 : 0;
    const a = n / N / N, at = 54 + (h - 1 - y) * stride + x * 3;
    for (let c = 0; c < 3; c++) b[at + c] = Math.round(bg[2 - c] + (fg[2 - c] - bg[2 - c]) * a);
  }
  return b;
}

mkdirSync(out, { recursive: true });
for (const s of SCALES) {
  const px = (v) => Math.round((v * s) / 4), save = (name, b) => writeFileSync(join(out, `${s}-${name}.bmp`), b);
  const d = px(BUBBLE), unit = (f) => (x, y) => f(x / d, y / d);
  save("me", bmp(d, d, unit(me), WHITE));
  save("ring", bmp(d, d, unit(ring), WHITE));
  COLORS.forEach((c, i) => save(`friend${i}`, bmp(d, d, unit(friend), c)));
  for (const [name, width] of Object.entries(PILLS)) {
    const w = px(width), h = px(PILL_H), p = px(PILL_PAD), r = h / 2;
    const pill = (x, y) => { x -= p; y -= p; const cx = Math.min(Math.max(x, r), w - r); return (x - cx) ** 2 + (y - r) ** 2 < r * r; };
    save(name, bmp(w + 2 * p, h + 2 * p, pill, WHITE));
    save(`${name}-hover`, bmp(w + 2 * p, h + 2 * p, pill, "#cfcfcf"));
  }
}
