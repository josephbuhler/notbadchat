// Shared by the test and the preview: real cores, each behind its own local page.
import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { crc32, deflateSync } from "node:zlib";
import { chromium } from "playwright-core";

export const button = (p, name) => p.getByRole("button", { name, exact: true });

export function launch(camera) {
  return chromium.launch({
    ignoreDefaultArgs: ["--hide-scrollbars"],
    executablePath: process.env.CHROME ?? "/usr/bin/google-chrome",
    args: ["--no-sandbox", "--use-fake-device-for-media-stream", "--use-fake-ui-for-media-stream", "--disable-features=WebRtcHideLocalIpsWithMdns",
      ...(camera ? [`--use-file-for-fake-video-capture=${camera}`] : [])],
  });
}

/** One running copy of NotBadChat with its own data folder. */
export async function host(port, env = {}) {
  const dir = mkdtempSync(join(tmpdir(), "notbadchat-"));
  const child = spawn("target/debug/notbadchat-devhost", [port, dir, "dist"], { stdio: "inherit", env: { ...process.env, ...env } });
  const url = `http://127.0.0.1:${port}`;
  const api = async (cmd, args = {}) => {
    const v = await (await fetch(`${url}/api`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ cmd, args }) })).json();
    if (v.error) throw new Error(`${cmd}: ${v.error}`);
    return v.ok;
  };
  for (let n = 0; ; n++) {
    try { await api("state"); break; } catch (e) { if (n > 80) throw e; await new Promise((r) => setTimeout(r, 100)); }
  }
  return {
    url, api, pid: child.pid,
    /** Runs the command as one of this person's AIs. */
    cli: (key, ...a) => execFileSync("target/debug/notbadchat", ["--key", key, ...a], { env: { ...process.env, NOTBADCHAT_DIR: dir }, encoding: "utf8" }),
    kill: () => child.kill(),
    remove: () => { child.kill(); rmSync(dir, { recursive: true, force: true }); },
  };
}

/** A relay on this computer. */
export async function relay() {
  const child = spawn("target/debug/notbadchat-devhost", ["relay"], { stdio: ["ignore", "pipe", "inherit"] });
  const url = await new Promise((ok, no) => {
    child.stdout.once("data", (d) => ok(String(d).trim()));
    child.once("exit", () => no(new Error("the relay did not start")));
  });
  return { url, kill: () => child.kill() };
}

export function png(w, h) {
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
