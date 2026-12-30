// A friend for the app on the same computer: accepts its link, and calls when the file "ring" appears.
import { existsSync, readFileSync } from "node:fs";
import { host } from "../lib.mjs";
const [, , log, dir] = process.argv;
const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));
const h = await host(8790);
await h.api("setup", { name: "Maya", email: "maya@example.com", avatar: "" });
let link;
while (!(link = existsSync(log) && readFileSync(log, "utf8").match(/^LINK (\S+)/m)?.[1])) await wait(300);
await h.api("add_friend", { link });
let f;
while (!((f = (await h.api("friends"))[0]) && f.state === "friend" && f.online)) await wait(300);
console.log("ONLINE");
while (!existsSync(`${dir}/ring`)) await wait(200);
await h.api("signal", { id: f.id, call: crypto.randomUUID(), kind: "offer", data: { sdp: "test", video: true } });
console.log("RANG");
await wait(60_000);
h.remove();
process.exit();
