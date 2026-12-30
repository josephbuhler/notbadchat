// Draws dmg.png, the background of the Mac download window. Run it by hand after a change: node src-tauri/installer/dmg.mjs
// It is drawn at twice the size and marked 144 dpi, so Finder shows it sharp on a Retina screen.
import { readFileSync, writeFileSync } from "node:fs";
import { crc32 } from "node:zlib";
import { launch } from "../../e2e/lib.mjs";

const font = readFileSync(new URL("../../node_modules/@fontsource-variable/mona-sans/files/mona-sans-latin-standard-normal.woff2", import.meta.url)).toString("base64");
// The icons go in the middle of the bubbles: see bundle.macOS.dmg in tauri.conf.json.
const html = `<style>
@font-face { font-family: Mona; src: url(data:font/woff2;base64,${font}); font-weight: 200 900; font-stretch: 75% 125%; }
* { margin: 0; box-sizing: border-box; }
body { width: 672px; height: 540px; background: #111111; color: #f4f4f4; font: 500 14px/20px Mona; position: relative; }
i { position: absolute; width: 248px; height: 248px; }
.app { left: 140px; top: 22px; background: #ff9ecb; border-radius: 50% 50% 0 50%; }
.apps { left: 388px; top: 270px; background: #f4f4f4; border-radius: 0 50% 50% 50%; }
div { position: absolute; left: 32px; top: 306px; width: 340px; }
h1 { font-size: 52px; line-height: 50px; font-weight: 800; font-stretch: 125%; letter-spacing: -0.02em; margin-bottom: 14px; }
p { color: #b4b4b4; margin-bottom: 8px; } b { color: #f4f4f4; font-weight: 700; }
</style><i class="app"></i><i class="apps"></i>
<div><h1>Drag it<br>over.</h1>
<p><b>First time you open it,</b> your Mac blocks it.<br>Press <b>Done</b>. Then in System Settings, under<br>Privacy &amp; Security, choose <b>Open Anyway</b>.</p></div>`;

const browser = await launch();
const page = await (await browser.newContext({ viewport: { width: 672, height: 540 }, deviceScaleFactor: 2 })).newPage();
await page.setContent(html);
await page.evaluate(() => document.fonts.ready);
const png = await page.screenshot();
await browser.close();

const phys = Buffer.alloc(21);
phys.writeUInt32BE(9, 0); phys.write("pHYs", 4); phys.writeUInt32BE(5669, 8); phys.writeUInt32BE(5669, 12); phys[16] = 1;
phys.writeUInt32BE(crc32(phys.subarray(4, 17)), 17);
writeFileSync(new URL("dmg.png", import.meta.url), Buffer.concat([png.subarray(0, 33), phys, png.subarray(33)]));
