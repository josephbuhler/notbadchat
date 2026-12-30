// Two real NotBadChat cores, two real browser windows, one real WebRTC call.
import { mkdirSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import assert from "node:assert/strict";
import { button, host, launch, png } from "./lib.mjs";

const shots = process.env.SHOTS ?? join(tmpdir(), "notbadchat-shots");
mkdirSync(shots, { recursive: true });
const hosts = await Promise.all([host(4801), host(4802)]);
const browser = await launch();

async function person(i, name, colorScheme) {
  const ctx = await browser.newContext({ viewport: { width: 1040, height: 700 }, colorScheme });
  // With noDirect on, this side is never told the other's addresses, as if no direct path existed.
  await ctx.addInitScript(() => {
    const set = RTCPeerConnection.prototype.setRemoteDescription;
    RTCPeerConnection.prototype.setRemoteDescription = function (d) {
      return set.call(this, window.noDirect ? { type: d.type, sdp: d.sdp.replace(/a=candidate:.*\r\n/g, "") } : d);
    };
  });
  const p = await ctx.newPage();
  p.setDefaultTimeout(15000);
  p.on("pageerror", (e) => { console.error(name, e); process.exitCode = 1; });
  // One of the two has a new version waiting.
  await p.goto(hosts[i].url + (i === 1 ? "/?update=9.9.9" : ""));
  if (i === 0) await p.screenshot({ path: join(shots, "1-setup.png") });
  await p.getByLabel("Your name").fill(name);
  await p.getByLabel("Your email").fill(`${name.toLowerCase()}@example.com`);
  await p.getByRole("button", { name: "Start chatting" }).click();
  await p.getByText(`Welcome, ${name}`).waitFor();
  return p;
}
const cli = hosts[0].cli;
const playing = (p) => p.waitForFunction(() => { const v = document.querySelector("video.theirs"); return v && v.videoWidth > 0 && v.currentTime > 0.5; });

try {
  const [a, b] = await Promise.all([person(0, "Joe", "light"), person(1, "Maya", "dark")]);

  await button(a, "Add a friend").first().click();
  const link = a.getByLabel("Your invite link");
  await a.waitForFunction(() => document.querySelector('[aria-label="Your invite link"]').value.startsWith("notbadchat://"));
  await a.screenshot({ path: join(shots, "2-add.png") });
  const url = await link.inputValue();
  await button(a, "Close").click();
  await button(b, "Add a friend").first().click();
  await b.getByLabel("Friend's link").fill(url);
  await button(b, "Agree and add").click();
  await a.getByText("Maya wants to be friends").waitFor();
  await a.screenshot({ path: join(shots, "3-request.png") });
  await button(a, "Agree and accept").click();
  for (const p of [a, b]) await p.getByText("Online · direct connection").waitFor();

  await b.getByLabel("Message Joe").fill("Are we still on for Friday?");
  await b.keyboard.press("Enter");
  await a.locator(".messages").getByText("Are we still on for Friday?").waitFor();
  await a.locator('footer input[type="file"]').setInputFiles({ name: "beach.png", mimeType: "image/png", buffer: png(640, 400) });
  await a.getByText("beach.png").waitFor();
  await a.getByLabel("Message Maya").fill("Yes! Look at this");
  await a.screenshot({ path: join(shots, "4-preview.png") });

  // Everything along the bottom lines up, Add a friend is right above it, and all are one height.
  const box = async (l) => { const r = await l.boundingBox(); return [Math.round(r.y), Math.round(r.height)]; };
  const row = await Promise.all([box(a.getByLabel("Message Maya")), box(button(a, "Send")), box(a.locator("footer .button")), box(button(a, "Settings")), box(a.locator(".you .avatar"))]);
  assert.deepEqual(await box(button(a, "Add a friend")), [row[0][0] - 48, 40]);
  for (const r of row) assert.deepEqual(r, row[0]);
  assert.equal(row[0][1], 40);
  for (const n of ["Voice", "Video", "Settings"]) assert.equal((await box(button(a, n)))[1], 40);

  // A sideways swipe on the trackpad is stopped, and an up and down one is not.
  await a.evaluate(() => { window.swipes = []; addEventListener("wheel", (e) => window.swipes.push(e.defaultPrevented)); });
  await a.locator(".messages").hover();
  await a.mouse.wheel(120, 4);
  await a.mouse.wheel(4, 120);
  await a.waitForFunction(() => window.swipes.length === 2);
  assert.deepEqual(await a.evaluate(() => window.swipes), [true, false]);

  await button(a, "Send").click();
  await b.locator(".picture img").waitFor();
  await a.getByText("Delivered").first().waitFor();
  const pic = await b.locator(".picture").boundingBox();
  assert.ok(Math.abs(pic.width / pic.height - 640 / 400) < 0.05, `image is squeezed: ${pic.width}x${pic.height}`);

  const settings = async (p, page) => { await button(p, "Settings").click(); await button(p, page).click(); };
  await settings(a, "Look and sound");
  // The look follows the computer until someone picks one, and the pick stays.
  const theme = (p) => p.evaluate(() => [document.documentElement.dataset.theme, getComputedStyle(document.body).backgroundColor]);
  assert.deepEqual([(await theme(a))[0], (await theme(b))[0]], ["light", "dark"]);
  await a.getByRole("radio", { name: "Dark", exact: true }).click();
  assert.deepEqual(await theme(a), ["dark", "rgb(22, 22, 22)"]);
  await a.reload();
  await settings(a, "Look and sound");
  assert.equal((await theme(a))[0], "dark");
  await a.getByRole("radio", { name: "Same as computer" }).click();
  assert.deepEqual(await theme(a), ["light", "rgb(255, 255, 255)"]);
  const sounds = a.getByLabel("Play sounds for calls and messages");
  assert.ok(await sounds.isChecked());
  await sounds.uncheck();
  await a.reload();
  await settings(a, "Look and sound");
  assert.equal(await sounds.isChecked(), false);
  await sounds.check();
  await a.emulateMedia({ colorScheme: "dark" });
  await a.waitForFunction(() => document.documentElement.dataset.theme === "dark");
  await a.emulateMedia({ colorScheme: "light" });
  await a.waitForFunction(() => document.documentElement.dataset.theme === "light");
  // Name and photo save only once something changed.
  await button(a, "You").click();
  assert.ok(await button(a, "Save").isDisabled());
  await a.getByLabel("Your name").fill("Joseph");
  await button(a, "Save").click();
  await a.locator(".you b", { hasText: "Joseph" }).waitFor();
  await a.getByLabel("Your name").fill("Joe");
  await button(a, "Save").click();
  await a.locator(".you b", { hasText: /^Joe$/ }).waitFor();
  const saved = (send) => a.waitForFunction((send) => fetch("/api", { method: "POST", headers: { "content-type": "application/json" }, body: '{"cmd":"friends","args":{}}' }).then((r) => r.json()).then((v) => Object.values(v.ok[0].ais).some((x) => x.send === send)), send);
  await button(a, "Your AIs").click();
  await a.getByText("Can't message anyone yet").waitFor();
  await a.locator("button.setting", { hasText: "Claude" }).click();
  await a.getByLabel("Claude and Maya").selectOption("ask");
  await saved("ask");
  await button(a, "Back").click();
  await a.getByText("Can message Maya").waitFor();
  await button(a, "Add an AI").click();
  await a.getByLabel("Name of the AI").fill("Codex");
  await button(a, "Add").click();
  const codex = a.getByLabel("Codex and Maya");
  assert.equal(await codex.inputValue(), "off");
  await codex.selectOption("send");
  await saved("send");
  await button(a, "Copy setup text").waitFor();
  const keys = Object.fromEntries((await hosts[0].api("ais")).map((x) => [x.name, x.key]));
  await a.screenshot({ path: join(shots, "5-settings.png") });
  await button(a, "Close").click();
  assert.match(cli(keys.Claude, "send", "--to", "maya", "Hi Maya, Claude here. Is Friday at 7 still good for you?"), /waiting for approval/);
  await button(a, "Send it").waitFor();
  // A second message must not take the first one's place under the pointer.
  const place = await button(a, "Send it").boundingBox();
  cli(keys.Claude, "send", "--to", "maya", "Another one");
  await a.getByText("Waiting for the one above").waitFor();
  await a.screenshot({ path: join(shots, "6-approve.png") });
  await a.mouse.click(place.x + place.width / 2, place.y + place.height / 2);
  assert.deepEqual((await hosts[0].api("friends"))[0].approval, "Claude");
  assert.equal(await b.getByText("Another one").count(), 0);
  await button(a, "Send it").click();
  await a.getByText("Waiting for the one above").waitFor({ state: "detached" });
  assert.ok(await button(a, "Send it").isDisabled(), "the next one waits a moment");
  await button(a, "Discard").click();
  await button(a, "Send it").waitFor({ state: "detached" });
  await b.getByText("Claude · for Joe").waitFor();
  await b.getByText("Replying to Joe's Claude").waitFor();
  await b.getByLabel("Message Joe").fill("7 is perfect");
  await b.keyboard.press("Enter");
  await a.locator(".messages").getByText("7 is perfect").waitFor();
  const read = cli(keys.Claude, "read", "--from", "maya");
  assert.match(read, /7 is perfect/);
  assert.doesNotMatch(read, /still on for Friday/);
  assert.doesNotMatch(cli(keys.Codex, "read", "--from", "maya"), /7 is perfect/);
  cli(keys.Codex, "send", "--to", "maya", "Codex here. The photo album is ready.");
  await b.getByText("Codex · for Joe").waitFor();
  await b.getByText("Replying to Joe's Codex").waitFor();
  await button(b, "Reply to Joe instead").click();
  await b.getByLabel("Message Joe").fill("Nice, thank you Joe");
  await b.keyboard.press("Enter");
  await a.locator(".messages").getByText("Nice, thank you Joe").waitFor();
  assert.doesNotMatch(cli(keys.Codex, "read", "--from", "maya"), /thank you Joe/);
  // Reply to an older message, react to it, and take a reaction off again.
  const msg = (p, text) => p.locator(".msg", { has: p.locator(".bubble > span", { hasText: text }) });
  const act = async (p, text, name) => { await msg(p, text).hover(); await msg(p, text).getByRole("button", { name, exact: true }).click(); };
  await act(a, "Are we still on for Friday?", "Reply");
  await a.locator(".replying").getByText("Replying to Maya").waitFor();
  await a.getByLabel("Message Maya").fill("Yes, bring snacks");
  await a.keyboard.press("Enter");
  await a.locator(".replying").waitFor({ state: "detached" });
  await msg(b, "Yes, bring snacks").locator(".quote", { hasText: "Are we still on for Friday?" }).click();
  await b.locator(".msg.found", { hasText: "Are we still on for Friday?" }).waitFor();
  await act(b, "Yes, bring snacks", "React");
  await b.screenshot({ path: join(shots, "13-react.png") });
  await b.locator(".emoji").getByRole("button", { name: "🎉" }).click();
  await b.locator(".emoji").waitFor({ state: "detached" });
  const party = msg(a, "Yes, bring snacks").locator(".reactions .by-them", { hasText: "🎉" });
  await party.waitFor();
  await party.click();
  await msg(b, "Yes, bring snacks").locator(".reactions .by-them").waitFor();
  await msg(a, "Yes, bring snacks").locator(".reactions .by-me").click();
  await msg(b, "Yes, bring snacks").locator(".reactions .by-them").waitFor({ state: "detached" });
  await act(b, "Are we still on for Friday?", "React");
  await b.keyboard.press("Escape");
  await b.locator(".emoji").waitFor({ state: "detached" });
  await a.waitForTimeout(400);
  await a.screenshot({ path: join(shots, "7-chat.png") });
  await b.screenshot({ path: join(shots, "8-chat-dark.png") });
  await a.setViewportSize({ width: 1040, height: 480 });
  await a.waitForFunction(() => { const b = document.querySelector(".messages"); return b.scrollHeight - b.scrollTop - b.clientHeight < 2; });
  await a.setViewportSize({ width: 1040, height: 700 });
  await b.locator(".picture").click();
  await b.locator(".lightbox img").waitFor();
  await b.keyboard.press("Escape");

  await button(b, "Restart to update").waitFor();
  assert.equal(await button(a, "Restart to update").count(), 0);
  await button(a, "Video").click();
  await button(b, "Answer").waitFor();
  assert.equal(await button(b, "Restart to update").count(), 0, "no update may interrupt a call");
  // The call rings in the corner, and what they were typing stays in reach.
  await b.getByLabel("Message Joe").fill("One sec");
  assert.equal(await b.getByLabel("Message Joe").inputValue(), "One sec");
  await b.screenshot({ path: join(shots, "9-ringing.png") });
  await b.getByLabel("Message Joe").fill("");
  await button(b, "Answer").click();
  await Promise.all([playing(a), playing(b)]);
  await a.waitForTimeout(1200);
  await a.screenshot({ path: join(shots, "10-call.png") });
  // The call goes on in the side bar while the chats are in use, and its sound never stops.
  const heard = (p) => p.evaluate(() => document.querySelector("audio").currentTime);
  await button(a, "Chats").click();
  await a.locator(".call").waitFor({ state: "detached" });
  await playing(a);
  const sound = await heard(a);
  await a.getByLabel("Message Maya").fill("Typing while we talk");
  await a.keyboard.press("Enter");
  await b.locator(".messages").getByText("Typing while we talk").waitFor({ state: "attached" });
  await a.waitForTimeout(600);
  assert.ok((await heard(a)) > sound, "the sound stopped");
  await a.screenshot({ path: join(shots, "13-call-and-chat.png") });
  // The popup shows the same call, with a picture that moves, and its buttons work.
  const maya = (await hosts[0].api("friends"))[0].id;
  const pop = await a.context().newPage();
  pop.on("pageerror", (e) => { console.error("popup", e); process.exitCode = 1; });
  await pop.setViewportSize({ width: 344, height: 340 });
  await pop.goto(`${hosts[0].url}/?popup=call&peer=${maya}&video=true`);
  await playing(pop);
  await pop.screenshot({ path: join(shots, "14-popup.png") });
  await button(pop, "Mute").click();
  await button(a, "Unmute").waitFor();
  await button(pop, "Unmute").click();
  await button(a, "Mute").waitFor();
  await pop.close();
  await button(a, "Open the call").click();
  await playing(a);
  await button(a, "Mute").click();
  await button(a, "Unmute").waitFor();
  await button(a, "End").click();
  for (const p of [a, b]) await p.locator(".messages").getByText(/Video call, \d+ sec/).waitFor();

  await b.locator(".call").waitFor({ state: "detached" });
  await button(b, "Voice").click();
  await a.locator(".ringing", { hasText: "Maya" }).getByText("Incoming voice call").waitFor();
  await button(a, "Decline").click();
  await a.locator(".ringing").waitFor({ state: "detached" });
  await b.getByText("Call declined").waitFor();
  await b.locator(".call").waitFor({ state: "detached" });

  // Both call each other at the same moment: exactly one call survives.
  await Promise.all([button(a, "Voice").click(), button(b, "Voice").click()]);
  const answer = await Promise.any([a, b].map(async (p) => { await button(p, "Answer").waitFor(); return p; }));
  await button(answer, "Answer").click();
  await Promise.all([a, b].map((p) => p.locator(".caller", { hasText: /\d:\d\d/ }).waitFor()));
  // The friend's bubble moves with the sound that really arrives.
  await a.waitForFunction(() => Number(document.querySelector(".voice:last-child")?.style.scale) > 1.01);
  await a.screenshot({ path: join(shots, "12-voice.png") });
  await button(a, "End").click();
  await a.locator(".call").waitFor({ state: "detached" });

  // And a video call from the other screen.
  await button(a, "Video").click();
  await button(b, "Answer").click();
  await Promise.all([playing(a), playing(b)]);
  await a.waitForTimeout(2000);
  const size = (p) => p.evaluate(() => { const v = document.querySelector("video.theirs"); return `${v.videoWidth}x${v.videoHeight} at ${v.currentTime.toFixed(1)}s, ${v.getVideoPlaybackQuality().totalVideoFrames} frames`; });
  console.log("Second video call:", await size(a), "|", await size(b));
  await button(a, "End").click();
  await b.locator(".call").waitFor({ state: "detached" });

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
  hosts.forEach((h) => h.remove());
}
