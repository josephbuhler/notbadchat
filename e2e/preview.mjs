// Screenshots every page of the real app, for looking at the design.
import { mkdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { button, host, launch, png } from "./lib.mjs";

const out = process.env.SHOTS ?? join(tmpdir(), "notbadchat-preview");
mkdirSync(out, { recursive: true });

/** A drawn figure for the camera, so no real person is in the preview. */
function camera(file, back, shirt, skin, hair) {
  const [w, h] = [640, 400], frames = [];
  const yuv = ([r, g, b]) => [0.299 * r + 0.587 * g + 0.114 * b, 128 - 0.169 * r - 0.331 * g + 0.5 * b, 128 + 0.5 * r - 0.419 * g - 0.081 * b];
  for (let f = 0; f < 20; f++) {
    const dx = Math.sin((f / 20) * 2 * Math.PI) * 6;
    const at = (x, y) => {
      const e = (cx, cy, rx, ry) => ((x - cx - dx) / rx) ** 2 + ((y - cy) / ry) ** 2 < 1;
      if (e(298, 178, 7, 9) || e(342, 178, 7, 9)) return [50, 40, 40];
      if (e(320, 214, 20, 9) && y > 214) return [170, 70, 70];
      if (e(320, 192, 62, 72) && y > 142) return skin;
      if (e(320, 172, 78, 84)) return hair;
      if (e(320, 262, 26, 40)) return skin;
      if (e(320, 400, 150, 124)) return shirt;
      return back.map((c) => c - y / 8);
    };
    const [Y, U, V] = [Buffer.alloc(w * h), Buffer.alloc((w * h) / 4), Buffer.alloc((w * h) / 4)];
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
      const c = yuv(at(x, y));
      Y[y * w + x] = c[0];
      if (!(x % 2) && !(y % 2)) { U[(y / 2) * (w / 2) + x / 2] = c[1]; V[(y / 2) * (w / 2) + x / 2] = c[2]; }
    }
    frames.push(Buffer.from("FRAME\n"), Y, U, V);
  }
  writeFileSync(file, Buffer.concat([Buffer.from(`YUV4MPEG2 W${w} H${h} F20:1 Ip A1:1 C420jpeg\n`), ...frames]));
  return file;
}

const cams = [
  camera(join(tmpdir(), "cam-a.y4m"), [205, 215, 225], [60, 110, 180], [225, 180, 150], [70, 50, 40]),
  camera(join(tmpdir(), "cam-b.y4m"), [235, 215, 195], [190, 90, 70], [190, 140, 105], [35, 28, 30]),
];
const [joe, maya, sam, priya] = await Promise.all([4811, 4812, 4813, 4814].map(host));
const browsers = await Promise.all(cams.map(launch));
const errors = [];
let n = 0;
const shot = async (p, name) => {
  await p.waitForTimeout(600);
  await p.screenshot({ path: join(out, `${String(++n).padStart(2, "0")}-${name}.png`) });
};
async function page(b, h, colorScheme = "light") {
  const p = await (await b.newContext({ viewport: { width: 1040, height: 700 }, deviceScaleFactor: 1.5, colorScheme })).newPage();
  p.setDefaultTimeout(15000);
  p.on("pageerror", (e) => errors.push(e));
  await p.goto(h.url);
  return p;
}
const until = async (f) => { for (let i = 0; i < 450; i++) { const v = await f(); if (v) return v; await new Promise((r) => setTimeout(r, 100)); } throw new Error("timed out"); };
async function befriend(a, b) {
  const { link } = await a.api("invite");
  const { id } = await b.api("add_friend", { link });
  const req = await until(async () => (await a.api("friends")).find((f) => f.state === "pending_in"));
  return { theirs: id, mine: req.id };
}
const online = (h, id) => until(async () => (await h.api("friends")).find((f) => f.id === id && f.online && f.state === "friend"));

try {
  const a = await page(browsers[0], joe);
  await a.getByLabel("Your name").fill("Theo");
  await a.getByLabel("Your email").fill("theo@example.com");
  await shot(a, "setup");
  await button(a, "Restore from a backup").click();
  await shot(a, "restore");
  await button(a, "Back").click();
  await a.getByLabel("Your name").fill("Theo");
  await a.getByLabel("Your email").fill("theo@example.com");
  await button(a, "Start chatting").click();
  await a.getByText("Welcome, Theo").waitFor();
  await shot(a, "welcome");
  await button(a, "Add a friend").first().click();
  await a.waitForFunction(() => document.querySelector('[aria-label="Your invite link"]').value.startsWith("notbadchat://"));
  await shot(a, "add-friend");
  await button(a, "Close").click();

  for (const [h, name] of [[maya, "Maya"], [sam, "Sam"], [priya, "Priya"]]) await h.api("setup", { name, email: `${name.toLowerCase()}@example.com`, avatar: "" });
  const s = await befriend(joe, sam);
  await joe.api("accept_friend", { id: s.mine });
  await online(sam, s.theirs);
  await sam.api("send", { id: s.theirs, text: "Movie night soon?" });
  await until(async () => (await joe.api("messages", { id: s.mine })).length);
  await joe.api("mark_read", { id: s.mine });
  // Killed, not closed, so it takes a while before Theo sees Sam as offline.
  sam.kill();
  const m = await befriend(joe, maya);
  await joe.api("accept_friend", { id: m.mine });
  await online(maya, m.theirs);
  await befriend(joe, priya);
  await a.getByText("Priya wants to be friends").waitFor();
  await a.locator("nav .person", { hasText: "Maya" }).click();
  await maya.api("send", { id: m.theirs, text: "Are we still on for Friday?" });
  await a.locator(".messages").getByText("Friday").waitFor();
  await shot(a, "friend-request");
  await button(a, "Agree and accept").click();
  await a.locator("nav .person", { hasText: "Priya" }).waitFor();
  const p = (await joe.api("friends")).find((f) => f.name === "Priya");
  const pj = (await priya.api("friends"))[0];
  await online(priya, pj.id);
  await a.locator("nav .person", { hasText: "Maya" }).click();
  await priya.api("send", { id: pj.id, text: "Hey Theo!" });
  await priya.api("send", { id: pj.id, text: "Got a minute later?" });
  await until(async () => (await joe.api("friends")).find((f) => f.id === s.mine && !f.online));
  await joe.api("send", { id: s.mine, text: "Yes! Saturday works for me" });

  await a.locator('footer input[type="file"]').setInputFiles({ name: "beach.png", mimeType: "image/png", buffer: png(640, 400) });
  await a.getByLabel("Message Maya").fill("Yes! Here is the spot");
  await a.getByText("beach.png").waitFor();
  await shot(a, "image-preview");
  await button(a, "Send").click();
  await a.getByText("Delivered").waitFor();

  await button(a, "Settings").click();
  await shot(a, "settings");
  await button(a, "Look and sound").click();
  await shot(a, "settings-look");
  await button(a, "Privacy").click();
  await shot(a, "settings-privacy");
  await button(a, "Your AIs").click();
  await a.locator("button.setting", { hasText: "Claude" }).click();
  await a.getByLabel("Claude and Maya").selectOption("ask");
  const { key } = (await joe.api("ais"))[0];
  await shot(a, "settings-claude");
  await a.getByLabel("Claude and Sam").click();
  await shot(a, "settings-choose");
  await a.keyboard.press("Escape");
  await button(a, "Your AIs").click();
  await button(a, "Add an AI").click();
  await a.getByLabel("Name of the AI").fill("Codex");
  await shot(a, "add-an-ai");
  await button(a, "Add").click();
  await a.getByLabel("Codex and Priya").selectOption("send");
  await shot(a, "settings-codex");
  await button(a, "Your AIs").click();
  await a.getByText("Can message Priya").waitFor();
  await shot(a, "settings-ais");
  await button(a, "Backup").click();
  await shot(a, "settings-backup");
  await button(a, "Updates").click();
  await shot(a, "settings-updates");
  await button(a, "Close").click();
  joe.cli(key, "send", "--to", "maya", "Hi Maya, Claude here. Is Friday at 7 still good for you?");
  await button(a, "Send it").waitFor();
  await a.waitForTimeout(2500); // the buttons wake up after a moment
  await a.mouse.move(700, 600);
  await shot(a, "ai-approval");
  await button(a, "Send it").click();
  await until(async () => (await maya.api("messages", { id: m.theirs })).length === 3);
  const b = await page(browsers[1], maya, "dark");
  await b.getByText("Replying to Theo's Claude").waitFor();
  await b.locator(".picture img").waitFor();
  await b.getByLabel("Message Theo").fill("7 is perfect");
  await shot(b, "reply-to-ai-dark");
  await b.keyboard.press("Enter");
  await a.locator(".messages").getByText("7 is perfect").waitFor();
  await shot(a, "chat");
  await a.locator(".picture").click();
  await a.locator(".lightbox img").waitFor();
  await shot(a, "image-open");
  await a.keyboard.press("Escape");
  await a.getByLabel("Search messages").fill("friday");
  await a.locator(".hits .person").first().waitFor();
  await shot(a, "search");
  await a.getByLabel("Search messages").fill("");
  await a.getByRole("button", { name: "About Maya" }).click();
  await a.setViewportSize({ width: 1040, height: 940 });
  await shot(a, "friend-info");
  await a.setViewportSize({ width: 1040, height: 700 });
  await button(a, "Close").click();
  const codexKey = (await joe.api("ais")).find((x) => x.name === "Codex").key;
  joe.cli(codexKey, "send", "--to", "priya", "Hi Priya, Codex here. Theo's photo album from Saturday is ready.");
  const fromCodex = await until(async () => (await priya.api("messages", { id: pj.id })).find((x) => x.ai));
  await priya.api("send", { id: pj.id, text: "Love it, thanks!", reply_to: fromCodex.id });
  await a.locator("nav .person", { hasText: "Priya" }).click();
  await a.locator(".messages").getByText("Love it").waitFor();
  await shot(a, "codex-chat");
  await a.locator("nav .person", { hasText: "Sam" }).click();
  await a.getByText("Waiting for Sam").waitFor();
  await shot(a, "offline-friend");
  await a.locator("nav .person", { hasText: "Maya" }).click();

  await button(a, "Video").click();
  await button(b, "Answer").waitFor();
  await shot(a, "calling");
  await shot(b, "incoming-call");
  // The small window that opens in the corner of the screen when the app is not in front.
  const pop = await b.context().newPage();
  await pop.setViewportSize({ width: 344, height: 144 });
  await pop.goto(`${maya.url}/?popup=ring&peer=${m.theirs}&video=true`);
  await pop.locator(".ringing").waitFor();
  await pop.waitForTimeout(600);
  await pop.screenshot({ path: join(out, "call-popup.png"), omitBackground: true });
  await pop.close();
  await button(b, "Answer").click();
  for (const x of [a, b]) await x.waitForFunction(() => { const v = document.querySelector("video.theirs"); return v?.videoWidth > 0 && v.currentTime > 1; });
  await a.waitForTimeout(2500);
  await shot(a, "video-call");
  await button(a, "Chats").click();
  await a.waitForTimeout(1200);
  await shot(a, "call-and-chat");
  const away = await a.context().newPage();
  await away.setViewportSize({ width: 344, height: 329 });
  await away.goto(`${joe.url}/?popup=call&peer=${m.mine}&video=true`);
  await away.waitForFunction(() => document.querySelector("video.theirs")?.currentTime > 1.5);
  await away.screenshot({ path: join(out, "call-popup-video.png"), omitBackground: true });
  await away.close();
  await button(a, "Open the call").click();
  await button(a, "End").click();
  await b.locator(".call").waitFor({ state: "detached" });
  await a.locator("nav .person", { hasText: "Priya" }).click();
  await button(b, "Voice").click();
  await button(a, "Answer").waitFor();
  await shot(a, "incoming-call-in-another-chat");
  await button(a, "Answer").click();
  await a.locator(".caller", { hasText: /\d:\d\d/ }).waitFor();
  await a.waitForTimeout(1200);
  await shot(a, "voice-call");
  await button(a, "Chats").click();
  await shot(a, "voice-call-and-chat");
  await button(a, "End").click();
  await a.locator(".call").waitFor({ state: "detached" });
  await button(a, "Settings").click();
  await button(a, "Look and sound").click();
  await a.getByRole("radio", { name: "Dark", exact: true }).click();
  await shot(a, "settings-look-dark");
  await button(a, "Your AIs").click();
  await shot(a, "settings-ais-dark");
  await a.locator("button.setting", { hasText: "Claude" }).click();
  await shot(a, "settings-claude-dark");
  await a.setViewportSize({ width: 640, height: 480 });
  await shot(a, "settings-small");
  await a.setViewportSize({ width: 1040, height: 700 });
  await button(a, "Close").click();
  await shot(a, "chat-dark");
  if (errors.length) throw errors[0];
  console.log(`${n} pages saved in ${out}`);
} catch (e) {
  process.exitCode = 1;
  console.error(e);
} finally {
  await Promise.all(browsers.map((x) => x.close()));
  [joe, maya, sam, priya].forEach((h) => h.remove());
}
