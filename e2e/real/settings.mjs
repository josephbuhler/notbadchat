// Opens every page of Settings in the real app and picks from its menu with the real mouse and keys: node settings.mjs <app> <screen command>
// The screen command is screen.sh or screen.ps1. Needs a "selftest" build and target/debug/notbadchat-devhost.
import { execSync, spawn } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { host } from "../lib.mjs";

const [, , app, screen] = process.argv, mac = process.platform === "darwin";
const run = (c) => { try { process.stdout.write(execSync(`${screen} ${c}`, { encoding: "utf8" })); } catch (e) { console.log(`command failed: ${c}\n${e.stdout}${e.stderr}`); } };
const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));
const maya = await host(4831, { NOTBADCHAT_ONLINE: "1" });
await maya.api("setup", { name: "Maya", email: "maya@example.com", avatar: "" });
const { link } = await maya.api("invite");
const log = join(mkdtempSync(join(tmpdir(), "settings-")), "selftest.log");
const child = spawn(app, { env: { ...process.env, SELFTEST_LOG: log, SELFTEST_POPUP: "settings", SELFTEST_LINK: link, SELFTEST_NAME: "Theo", NOTBADCHAT_DIR: mkdtempSync(join(tmpdir(), "settings-app-")) }, stdio: "inherit" });
let done = 0, ended = false, accepted = false;
for (const end = Date.now() + 200_000; !ended && Date.now() < end; await wait(200)) {
  if (!accepted) {
    const theo = (await maya.api("friends")).find((f) => f.state === "pending_in");
    if (theo) { await maya.api("accept_friend", { id: theo.id }); accepted = true; run("front"); }
  }
  const lines = existsSync(log) ? readFileSync(log, "utf8").split("\n").slice(0, -1) : [];
  for (; done < lines.length; done++) {
    const [what, ...rest] = lines[done].split(" ");
    console.log(lines[done]);
    // A Mac asks if the friend may use the local network. Its Allow button is over an empty part of this page.
    if (mac && lines[done] === "PAGE privacy") { run("press 570 339"); await wait(1000); }
    if (what === "PAGE") run("front");
    if (what === "PAGE") run(`shot settings-${rest[0]}`);
    if (what === "MENU") {
      run("front");
      run(mac ? `click-in ${rest.slice(2).join(" ")}` : `click ${rest.slice(0, 2).join(" ")}`);
      await wait(1000);
      run("shot settings-menu");
      run("key arrow-down");
      await wait(1000);
      run("shot settings-menu-down");
      run("key return");
      await wait(1000);
      run("shot settings-menu-after");
    }
    if (what === "DONE" || what === "FAIL") ended = true;
  }
}
child.kill();
maya.remove();
if (!existsSync(log) || !/^DONE$/m.test(readFileSync(log, "utf8")) || /^FAIL/m.test(readFileSync(log, "utf8"))) process.exitCode = 1;
console.log(process.exitCode ? "settings: FAILED" : "settings: all good");
