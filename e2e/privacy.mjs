// Who may see an IP address, what the app says without a direct connection, and checking a friend. On the real
// screens and with a real relay on this computer.
import { mkdirSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import assert from "node:assert/strict";
import { button, host, launch, relay } from "./lib.mjs";

const shots = process.env.SHOTS ?? join(tmpdir(), "notbadchat-shots");
mkdirSync(shots, { recursive: true });
const middle = await relay();
// Theo is on a network that lets no direct connection through.
const hosts = await Promise.all([4821, 4822, 4823].map((port, i) => host(port, { TEST_RELAY: middle.url, ...(i === 2 && { TEST_NO_DIRECT: "1" }) })));
const browser = await launch();
const until = async (what, f) => { for (let i = 0; i < 300; i++) { const v = await f(); if (v) return v; await new Promise((r) => setTimeout(r, 100)); } throw new Error(`timed out: ${what}`); };

async function person(i, name, colorScheme) {
  const ctx = await browser.newContext({ viewport: { width: 1040, height: 900 }, deviceScaleFactor: 1.5, colorScheme });
  // Keeps what each call was told, to look for addresses in it.
  await ctx.addInitScript(() => {
    window.calls = [];
    const Real = window.RTCPeerConnection;
    window.RTCPeerConnection = class extends Real {
      constructor(c) { super(c); if (c) window.calls.push(this); this.told = []; }
      setRemoteDescription(d) { this.told.push(d.sdp); return super.setRemoteDescription(d); }
      addIceCandidate(c) { this.tunnel = Number(c.candidate.split(" ")[5]); return super.addIceCandidate(c); }
    };
  });
  const p = await ctx.newPage();
  p.setDefaultTimeout(20000);
  p.on("pageerror", (e) => { console.error(name, e); process.exitCode = 1; });
  await hosts[i].api("setup", { name, email: `${name.toLowerCase()}@example.com`, avatar: "" });
  await p.goto(hosts[i].url);
  return p;
}
/** What the last call was told, and every way it tried to reach the friend. */
const ways = (p) => p.evaluate(async () => {
  const c = window.calls.at(-1), all = [...(await c.getStats()).values()];
  return {
    servers: c.getConfiguration().iceServers.length, told: c.told.join(""), tunnel: c.tunnel,
    tried: [...new Set(all.filter((s) => s.type === "candidate-pair").map((s) => all.find((x) => x.id === s.remoteCandidateId).port))],
  };
});
const playing = (p) => p.waitForFunction(() => { const v = document.querySelector("video.theirs"); return v && v.videoWidth > 0 && v.currentTime > 1; });

try {
  const [a, b] = await Promise.all([person(0, "Joe", "light"), person(1, "Maya", "dark")]);
  await button(b, "How it works").click();
  await b.getByText("There is no NotBadChat server").waitFor();
  await b.setViewportSize({ width: 1040, height: 1240 });
  await b.waitForTimeout(400);
  await b.screenshot({ path: join(shots, "26-how-dark.png") });
  await b.setViewportSize({ width: 1040, height: 900 });
  await button(b, "Close").click();
  // Friends get the relay's address with the link, as the address lookup would give them in the real app.
  const linkOf = (i) => until("the relay", async () => { const { link } = await hosts[i].api("invite"); return atob(link.split("/").at(-1).replaceAll("-", "+").replaceAll("_", "/")).includes("Relay") && link; });
  const link = await linkOf(0);
  await button(b, "Add a friend").first().click();
  await b.getByLabel("Friend's link").fill(link);
  await b.getByText("You agree that you two can see each other's IP address, which shows roughly where you are.").waitFor();
  await b.waitForTimeout(400);
  await b.screenshot({ path: join(shots, "31-add-dark.png") });
  await button(b, "Agree and add").click();
  await a.getByText("You agree that you two can see each other's IP address, which shows roughly where you are.").waitFor();
  assert.equal((await hosts[1].api("friends"))[0].direct, false, "nothing direct before both agreed");
  await a.waitForTimeout(400);
  await a.screenshot({ path: join(shots, "30-request.png") });
  await button(a, "Agree and accept").click();
  for (const p of [a, b]) await p.getByText("Online · direct connection").waitFor();

  const joe = (await hosts[1].api("friends"))[0].id;
  // Both read the same number, in the same order.
  const maya = (await hosts[0].api("friends"))[0].id;
  await button(a, "About Maya").click();
  await button(b, "About Joe").click();
  const number = async (p) => { await p.locator(".safety span").first().waitFor(); return p.locator(".safety span").allInnerTexts(); };
  const seen = await number(a);
  assert.equal(seen.length, 12);
  assert.ok(seen.every((d) => /^\d{5}$/.test(d)));
  assert.deepEqual(await number(b), seen);
  await a.waitForTimeout(400);
  await a.screenshot({ path: join(shots, "20-safety-number.png") });
  await b.screenshot({ path: join(shots, "21-safety-number-dark.png") });
  await button(a, "The numbers match").click();
  await a.getByRole("heading", { name: "You checked that this is Maya" }).waitFor();
  await a.screenshot({ path: join(shots, "22-checked.png") });
  await button(a, "Close").click();
  await button(b, "Close").click();
  await a.getByRole("img", { name: "You checked that this is Maya" }).waitFor();
  assert.equal(await b.getByRole("img", { name: "You checked that this is Joe" }).count(), 0, "each side checks for itself");

  await button(a, "Settings").click();
  await button(a, "Privacy").click();
  // It opens on the page itself, and closes again.
  const how = a.getByRole("button", { name: "How it works and who sees what" });
  assert.equal(await a.getByText("Not your IP address.").isVisible(), false);
  await how.click();
  await a.getByText("Not your IP address.").waitFor();
  assert.ok(await a.getByRole("heading", { name: "Settings" }).isVisible(), "Settings stays open");
  await a.waitForTimeout(400);
  await a.screenshot({ path: join(shots, "25-how.png") });
  await a.getByText("Who can see what").scrollIntoViewIfNeeded();
  await a.getByText("Good to know").scrollIntoViewIfNeeded();
  await a.screenshot({ path: join(shots, "25-how-more.png") });
  await how.click();
  await a.getByText("Not your IP address.").waitFor({ state: "hidden" });
  await button(a, "Close").click();

  // Whoever calls, neither side is told an address and neither tries any way but the tunnel.
  for (const [from, to] of [[a, b], [b, a]]) {
    await button(from, "Video").click();
    await button(to, "Answer").click();
    await Promise.all([playing(a), playing(b)]);
    for (const p of [a, b]) {
      const w = await ways(p);
      assert.ok(w.told.includes("ice-ufrag") && !/candidate/i.test(w.told), "an address was sent");
      assert.deepEqual([...w.told.matchAll(/IN IP\d \S+/g)].map((m) => m[0]).filter((x) => x !== "IN IP4 0.0.0.0"), []);
      assert.deepEqual(w.tried, [w.tunnel], "another way was tried");
    }
    for (const p of [a, b]) assert.equal((await ways(p)).servers, 0);
    await button(from, "Chats").click();
    await button(from, "End").click();
    for (const p of [a, b]) { await p.locator(".call").waitFor({ state: "detached" }); await p.locator(".small-call").waitFor({ state: "detached" }); }
    await a.waitForTimeout(500);
  }
  await hosts[0].api("send", { id: maya, text: "Still here" });
  await b.locator(".messages").getByText("Still here").waitFor();

  // Theo can be found and accepted, but nothing else goes through, and both sides say why.
  const t = await person(2, "Theo", "light");
  const theo = (await hosts[0].api("add_friend", { link: await linkOf(2) })).id;
  await button(t, "Agree and accept").click();
  await a.locator(".person", { hasText: "Theo" }).click();
  await a.getByText("Online · connecting…").waitFor();
  await hosts[0].api("send", { id: theo, text: "Are you coming on Friday?" });
  await a.getByRole("heading", { name: "No direct connection to Theo" }).waitFor({ timeout: 60000 });
  await t.getByText("seems to block direct connections").waitFor({ timeout: 60000 });
  await a.getByText("Waiting for a direct connection").waitFor();
  assert.ok(await button(a, "Voice").isDisabled() && await button(a, "Video").isDisabled());
  assert.equal((await hosts[2].api("messages", { id: (await hosts[2].api("friends"))[0].id })).length, 0);
  await a.waitForTimeout(400);
  await a.screenshot({ path: join(shots, "32-no-direct.png") });
  await t.screenshot({ path: join(shots, "33-blocked.png") });

  // Someone who hid their address before agrees first.
  await b.locator(".person", { hasText: "Joe" }).click();
  await hosts[1].api("set_friend", { id: joe, agreed: false });
  await b.getByRole("heading", { name: "Connect to Joe again?" }).waitFor();
  await b.waitForTimeout(400);
  await b.screenshot({ path: join(shots, "34-agree-dark.png") });
  await button(b, "Agree and connect").click();
  await b.getByText("Online · direct connection").waitFor();

  middle.kill();
  await t.getByRole("heading", { name: "Can't look for friends right now" }).waitFor({ timeout: 90000 });
  await b.getByText("Online · direct connection").waitFor();
  await t.screenshot({ path: join(shots, "35-helper.png") });
  console.log("privacy: all good");
} catch (e) {
  process.exitCode = 1;
  console.error(e);
} finally {
  await browser.close();
  hosts.forEach((h) => h.remove());
  middle.kill();
}
