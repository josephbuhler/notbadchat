// Two real GoodChat cores, two real browser windows, one real WebRTC call.
import { spawn, execFileSync } from "node:child_process";
import { mkdtempSync, mkdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { deflateSync, crc32 } from "node:zlib";
import assert from "node:assert/strict";
import { chromium } from "playwright-core";

const shots = process.env.SHOTS ?? join(tmpdir(), "goodchat-shots");
mkdirSync(shots, { recursive: true });
const dirs = [0, 1].map(() => mkdtempSync(join(tmpdir(), "goodchat-")));
const ports = [4801, 4802];
const hosts = dirs.map((d, i) => spawn("target/debug/goodchat-devhost", [ports[i], d, "dist"], { stdio: "inherit" }));
const browser = await chromium.launch({
  executablePath: process.env.CHROME ?? "/usr/bin/google-chrome",
  args: ["--no-sandbox", "--use-fake-device-for-media-stream", "--use-fake-ui-for-media-stream", "--disable-features=WebRtcHideLocalIpsWithMdns"],
});

function png(w, h) {
  const raw = Buffer.alloc((w * 3 + 1) * h);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const hill = y > h * 0.55 + Math.sin(x / 40) * 24;
    raw.set(hill ? [70, 140, 90] : [120 + y / 3, 180, 230], y * (w * 3 + 1) + 1 + x * 3);
  }
  const chunk = (t, d) => {
    const b = Buffer.concat([Buffer.from(t), d]), o = Buffer.alloc(d.length + 12);
    o.writeUInt32BE(d.length); b.copy(o, 4); o.writeUInt32BE(crc32(b), d.length + 8);
    return o;
  };
  const head = Buffer.alloc(13);
  head.writeUInt32BE(w); head.writeUInt32BE(h, 4); head.set([8, 2], 8);
  return Buffer.concat([Buffer.from("\x89PNG\r\n\x1a\n", "latin1"), chunk("IHDR", head), chunk("IDAT", deflateSync(raw)), chunk("IEND", Buffer.alloc(0))]);
}

async function person(i, name, colorScheme) {
  const ctx = await browser.newContext({ viewport: { width: 1040, height: 700 }, colorScheme });
  const p = await ctx.newPage();
  p.setDefaultTimeout(15000);
  p.on("pageerror", (e) => { console.error(name, e); process.exitCode = 1; });
  for (let n = 0; ; n++) {
    try { await p.goto(`http://127.0.0.1:${ports[i]}`); break; } catch (e) { if (n > 50) throw e; await new Promise((r) => setTimeout(r, 100)); }
  }
  if (i === 0) await p.screenshot({ path: join(shots, "1-setup.png") });
  await p.getByLabel("Your name").fill(name);
  await p.getByLabel("Your email").fill(`${name.toLowerCase()}@example.com`);
  await p.getByRole("button", { name: "Start chatting" }).click();
  await p.getByText(`Welcome, ${name}`).waitFor();
  return p;
}
const button = (p, name) => p.getByRole("button", { name, exact: true });
const cli = (...a) => execFileSync("target/debug/goodchat", a, { env: { ...process.env, GOODCHAT_DIR: dirs[0] }, encoding: "utf8" });
const playing = (p) => p.waitForFunction(() => { const v = document.querySelector("video.theirs"); return v && v.videoWidth > 0 && v.currentTime > 0.5; });

try {
  const [a, b] = await Promise.all([person(0, "Joe", "light"), person(1, "Maya", "dark")]);

  await button(a, "Add a friend").first().click();
  const link = a.getByLabel("Your invite link");
  await a.waitForFunction(() => document.querySelector('[aria-label="Your invite link"]').value.startsWith("goodchat://"));
  await a.screenshot({ path: join(shots, "2-add.png") });
  const url = await link.inputValue();
  await button(a, "Close").click();
  await button(b, "Add a friend").first().click();
  await b.getByLabel("Friend's link").fill(url);
  await button(b, "Add").click();
  await a.getByText("Maya wants to be friends").waitFor();
  await a.screenshot({ path: join(shots, "3-request.png") });
  await button(a, "Accept").click();
  for (const p of [a, b]) await p.getByText("Online · direct connection").waitFor();

  await b.getByLabel("Message Joe").fill("Are we still on for Friday?");
  await b.keyboard.press("Enter");
  await a.locator(".messages").getByText("Are we still on for Friday?").waitFor();
  await a.locator('footer input[type="file"]').setInputFiles({ name: "beach.png", mimeType: "image/png", buffer: png(640, 400) });
  await a.getByText("beach.png").waitFor();
  await a.getByLabel("Message Maya").fill("Yes! Look at this");
  await a.screenshot({ path: join(shots, "4-preview.png") });

  // The rule joseph asked for: everything in the row, and Add a friend, is the same height and lines up.
  const box = async (l) => { const r = await l.boundingBox(); return [Math.round(r.y), Math.round(r.height)]; };
  const row = await Promise.all([box(a.getByLabel("Message Maya")), box(button(a, "Send")), box(a.locator("footer .button")), box(button(a, "Add a friend"))]);
  for (const r of row) assert.deepEqual(r, row[0]);
  assert.equal(row[0][1], 40);
  for (const n of ["Voice", "Video", "Settings"]) assert.equal((await box(button(a, n)))[1], 40);

  await button(a, "Send").click();
  await b.locator(".picture img").waitFor();
  await a.getByText("Delivered").first().waitFor();
  const pic = await b.locator(".picture").boundingBox();
  assert.ok(Math.abs(pic.width / pic.height - 640 / 400) < 0.05, `image is squeezed: ${pic.width}x${pic.height}`);

  await button(a, "Settings").click();
  await a.getByRole("radio", { name: "Ask me first" }).click();
  await a.getByRole("radio", { name: "Ask me first", checked: true }).waitFor();
  await a.screenshot({ path: join(shots, "5-settings.png") });
  await button(a, "Close").click();
  assert.match(cli("send", "--to", "maya", "Hi Maya, Claude here. Is Friday at 7 still good for you?"), /waiting for approval/);
  await button(a, "Send it").waitFor();
  await a.screenshot({ path: join(shots, "6-approve.png") });
  await button(a, "Send it").click();
  await b.getByText("Claude · for Joe").waitFor();
  await b.getByText("Replying to Joe's Claude").waitFor();
  await b.getByLabel("Message Joe").fill("7 is perfect");
  await b.keyboard.press("Enter");
  await a.locator(".messages").getByText("7 is perfect").waitFor();
  const read = cli("read", "--from", "maya");
  assert.match(read, /7 is perfect/);
  assert.doesNotMatch(read, /still on for Friday/);
  await a.waitForTimeout(400);
  await a.screenshot({ path: join(shots, "7-chat.png") });
  await b.screenshot({ path: join(shots, "8-chat-dark.png") });
  await b.locator(".picture").click();
  await b.locator(".lightbox img").waitFor();
  await b.keyboard.press("Escape");

  await button(a, "Video").click();
  await button(b, "Answer").waitFor();
  await b.screenshot({ path: join(shots, "9-ringing.png") });
  await button(b, "Answer").click();
  await Promise.all([playing(a), playing(b)]);
  await a.waitForTimeout(1200);
  await a.screenshot({ path: join(shots, "10-call.png") });
  await button(a, "Mute").click();
  await button(a, "Unmute").waitFor();
  await button(a, "End").click();
  for (const p of [a, b]) await p.locator(".messages").getByText(/Video call, \d+ sec/).waitFor();

  await b.locator(".call").waitFor({ state: "detached" });
  await button(b, "Voice").click();
  await button(a, "Decline").click();
  await b.getByText("Call declined").waitFor();
  await b.locator(".call").waitFor({ state: "detached" });

  // Both call each other at the same moment: exactly one call survives.
  await Promise.all([button(a, "Voice").click(), button(b, "Voice").click()]);
  const answer = await Promise.any([a, b].map(async (p) => { await button(p, "Answer").waitFor(); return p; }));
  await button(answer, "Answer").click();
  await Promise.all([a, b].map((p) => p.locator(".caller", { hasText: /\d:\d\d/ }).waitFor()));
  await button(a, "End").click();
  await a.locator(".call").waitFor({ state: "detached" });

  await a.getByLabel("Search messages").fill("perfect");
  await a.locator(".hits").getByText("7 is perfect").waitFor();
  await a.getByLabel("Search messages").fill("");

  await b.close();
  hosts[1].kill();
  await a.locator(".status", { hasText: "Offline" }).waitFor({ timeout: 45000 });
  assert.ok(await button(a, "Video").isDisabled());
  await a.getByLabel("Message Maya").fill("See you Friday");
  await a.keyboard.press("Enter");
  await a.getByText("Waiting for Maya").waitFor();
  await a.screenshot({ path: join(shots, "11-offline.png") });
  console.log("All steps passed. Screenshots:", shots);
} catch (e) {
  process.exitCode = 1;
  console.error(e);
  let n = 0;
  for (const c of browser.contexts()) for (const p of c.pages()) await p.screenshot({ path: join(shots, `fail-${n++}.png`) });
} finally {
  await browser.close();
  hosts.forEach((h) => h.kill());
  dirs.forEach((d) => rmSync(d, { recursive: true, force: true }));
}
