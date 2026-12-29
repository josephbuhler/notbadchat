// Builds the `notbadchat` command and puts it where Tauri bundles it from.
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync } from "node:fs";

const host = execFileSync("rustc", ["-vV"], { encoding: "utf8" }).match(/host: (\S+)/)[1];
const at = process.argv.indexOf("--target");
const target = at > 0 ? process.argv[at + 1] : host;
const exe = target.includes("windows") ? ".exe" : "";
const release = !process.argv.includes("--debug");
execFileSync("cargo", ["build", "-p", "notbadchat-cli", "--target", target, ...(release ? ["--release"] : [])], { stdio: "inherit" });
mkdirSync("src-tauri/binaries", { recursive: true });
copyFileSync(`target/${target}/${release ? "release" : "debug"}/notbadchat${exe}`, `src-tauri/binaries/notbadchat-${target}${exe}`);
