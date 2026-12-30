// Hiding an IP address, and checking a friend, on the real screens and with a real relay on this computer.
import { mkdirSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import assert from "node:assert/strict";
import { button, host, launch, relay } from "./lib.mjs";

const shots = process.env.SHOTS ?? join(tmpdir(), "notbadchat-shots");
mkdirSync(shots, { recursive: true });
const middle = await relay();
const hosts = await Promise.all([4821, 4822].map((port) => host(port, { TEST_RELAY: middle.url })));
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
  const link = await until("the relay", async () => { const { link } = await hosts[0].api("invite"); return atob(link.split("/").at(-1).replaceAll("-", "+").replaceAll("_", "/")).includes("Relay") && link; });
  const joe = (await hosts[1].api("add_friend", { link })).id;
  await button(a, "Accept").click();
  for (const p of [a, b]) await p.getByText("Online · direct connection").waitFor();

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
  const hide = a.getByLabel("Hide my IP address from friends");
  assert.equal(await hide.isChecked(), false);
  await hide.click();
  await a.waitForFunction(() => { const i = document.querySelector('[aria-label="Hide my IP address from friends"]'); return i.checked && !i.disabled; });
  await until("Maya to come back", async () => (await hosts[0].api("friends"))[0].online);
  await a.waitForTimeout(500);
  await a.screenshot({ path: join(shots, "23-hide-ip.png") });
  await a.getByRole("button", { name: "How it works and who sees what" }).click();
  await a.getByText("Not your IP address, unless they saw it before you hid it.").waitFor();
  await a.setViewportSize({ width: 1040, height: 1240 });
  await a.waitForTimeout(400);
  await a.screenshot({ path: join(shots, "25-how-hidden.png") });
  await a.setViewportSize({ width: 1040, height: 900 });
  await button(a, "Close").click();
  await a.getByText("Online · IP address hidden").waitFor();
  await b.getByText("Online · through a relay").waitFor();
  await a.screenshot({ path: join(shots, "24-hidden-chat.png") });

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
    assert.equal((await ways(a)).servers, 0);
    await button(from, "Chats").click();
    if (from === a) {
      await button(a, "Settings").click();
      await button(a, "Privacy").click();
      assert.ok(await hide.isDisabled(), "not during a call");
      await button(a, "Close").click();
    }
    await button(from, "End").click();
    for (const p of [a, b]) { await p.locator(".call").waitFor({ state: "detached" }); await p.locator(".small-call").waitFor({ state: "detached" }); }
    await a.waitForTimeout(500);
  }
  await hosts[0].api("send", { id: maya, text: "Still here" });
  await b.locator(".messages").getByText("Still here").waitFor();
  assert.equal((await hosts[1].api("friends")).find((f) => f.id === joe).direct, false);
  console.log("privacy: all good");
} catch (e) {
  process.exitCode = 1;
  console.error(e);
} finally {
  await browser.close();
  hosts.forEach((h) => h.remove());
  middle.kill();
}
