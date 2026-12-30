// Prints latest.json, the file the app reads to find a new version. Every file must have its .sig beside it,
// made by the key that belongs to the public key the app has. Anything else could never be installed.
// node scripts/latest.mjs <public key> <version> <address of the files> <folder> <platform>=<file> ...
import { createHash, createPublicKey, verify } from "node:crypto";
import { readFileSync } from "node:fs";
import { join } from "node:path";

const NAMES = { "macOS-ARM64": "darwin-aarch64", "macOS-X64": "darwin-x86_64", "Windows-ARM64": "windows-aarch64", "Windows-X64": "windows-x86_64" };
const [pub, version, base, dir, ...files] = process.argv.slice(2);
const line = (b64, n) => Buffer.from(b64, "base64").toString().split(/\r?\n/)[n];
// Both start with two letters and the key's number, eight bytes.
const owner = Buffer.from(line(pub, 1), "base64");
const key = createPublicKey({ key: Buffer.concat([Buffer.from("302a300506032b6570032100", "hex"), owner.subarray(10)]), format: "der", type: "spki" });

const platforms = Object.fromEntries(files.map((f) => {
  const [on, name] = f.split("=");
  const signature = readFileSync(join(dir, `${name}.sig`), "utf8").trim();
  const s = Buffer.from(line(signature, 1), "base64");
  const hash = createHash("blake2b512").update(readFileSync(join(dir, name))).digest();
  if (!s.subarray(2, 10).equals(owner.subarray(2, 10)) || !verify(null, hash, key, s.subarray(10))) throw new Error(`${name} is not signed by the key the app knows`);
  if (!NAMES[on]) throw new Error(`unknown platform ${on}`);
  return [NAMES[on], { url: `${base}/${name}`, signature }];
}));
console.log(JSON.stringify({ version, platforms }, null, 2));
