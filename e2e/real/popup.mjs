// A friend calls the real app while another window is in front: node popup.mjs <app> <cover command> <click command> <screenshot command>
// The cover command puts another window in front. The click command gets x and y, the screenshot command gets a name. Needs a "selftest" build and target/debug/notbadchat-devhost.
import { execSync, spawn } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { host } from "../lib.mjs";

const [, , app, cover, click, shot] = process.argv;
const run = (c) => { try { process.stdout.write(execSync(c, { encoding: "utf8" })); } catch (e) { console.log(`command failed: ${c}\n${e.stdout}${e.stderr}`); } };
const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));
const until = async (f, secs = 60) => { for (const end = Date.now() + secs * 1000; Date.now() < end; await wait(200)) { const v = await f(); if (v) return v; } };
let failed = 0;
const check = (what, ok, more = "") => { console.log(ok ? "ok  " : "FAIL", what, more); if (!ok) failed++; };

const maya = await host(4821, { NOTBADCHAT_ONLINE: "1" });
await maya.api("setup", { name: "Maya", email: "maya@example.com", avatar: "" });
const { link } = await maya.api("invite");
const heard = [];
const stop = new AbortController();
const events = await fetch(`${maya.url}/events`, { signal: stop.signal });
void (async () => { try { for await (const b of events.body.pipeThrough(new TextDecoderStream())) for (const l of b.split("\n")) if (l.startsWith("data:")) heard.push(JSON.parse(l.slice(5))); } catch { /* Closed at the end. */ } })();

const log = join(mkdtempSync(join(tmpdir(), "popup-")), "selftest.log");
const child = spawn(app, { env: { ...process.env, SELFTEST_LOG: log, SELFTEST_POPUP: "1", SELFTEST_LINK: link, SELFTEST_NAME: "Theo", NOTBADCHAT_DIR: mkdtempSync(join(tmpdir(), "popup-app-")) }, stdio: "inherit" });
const seen = (id, kind) => heard.find((e) => e.type === "signal" && e.call === id && e.kind === kind);
try {
  const theo = await until(async () => (await maya.api("friends")).find((f) => f.state === "pending_in"), 60);
  if (!theo) throw new Error(`the app never asked to be friends: ${existsSync(log) && readFileSync(log, "utf8")}`);
  await maya.api("accept_friend", { id: theo.id });
  await until(async () => (await maya.api("friends")).find((f) => f.online));
  await wait(2000);
  run(cover);
  await wait(2000);
  const ring = (id, video) => maya.api("signal", { id: theo.id, call: id, kind: "offer", data: { sdp: "v=0", video } });
  // Printed by the app in a selftest build when the popup is shown: its place and size in real pixels.
  const popup = async (n) => (await until(() => existsSync(log) && readFileSync(log, "utf8").match(/^POPUP .*$/gm)?.[n], 20))?.split(" ").slice(1).map(Number);

  // The buttons are 108 px down in a popup that is 344 px wide, on a screen of any scale.
  const press = ([x, y, w], at) => run(`${click} ${Math.round(x + (at * w) / 344)} ${Math.round(y + (108 * w) / 344)}`);

  run(`${shot} popup-0-before`);
  await ring("one", true);
  const a = await popup(0);
  check("a call opens the popup", !!a, a);
  await wait(1500);
  run(`${shot} popup-1-video-call`);
  if (a) press(a, 258);
  const no = await until(() => seen("one", "end"), 10);
  check("Decline tells the friend", no?.data?.reason === "declined", JSON.stringify(no?.data));
  await wait(1000);
  run(`${shot} popup-2-declined`);

  await ring("two", false);
  const b = await popup(1);
  await wait(1000);
  await maya.api("signal", { id: theo.id, call: "two", kind: "end", data: { reason: "missed" } });
  await wait(1000);
  run(`${shot} popup-3-friend-hung-up`);
  check("a second call opens it again", !!b, b);

  await ring("three", false);
  const c = await popup(2);
  await wait(1500);
  if (c) press(c, 86);
  await wait(500);
  run(`${shot} popup-4-answered`);
  // These calls are pretend, so an answered one can only fail. That still proves the click reached the call.
  const yes = await until(() => seen("three", "end"), 30);
  check("Answer takes the call", yes?.data?.reason === "failed", JSON.stringify(yes?.data));
} catch (e) { check("the test ran", false, e.message); }
stop.abort();
child.kill();
maya.remove();
if (existsSync(log)) console.log(readFileSync(log, "utf8"));
// Not process.exit, which can cut off what is still being printed.
process.exitCode = failed ? 1 : 0;
