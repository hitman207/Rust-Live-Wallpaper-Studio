import { spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const mode = process.argv[2] === "release" ? "release" : "debug";
const args = ["build", "--manifest-path", resolve(root, "crates/live-host/Cargo.toml")];
if (mode === "release") args.push("--release");

const result = spawnSync("cargo", args, { cwd: root, stdio: "inherit" });
if (result.status !== 0) process.exit(result.status ?? 1);

const source = resolve(root, `crates/live-host/target/${mode}/wallpaper-live-host.exe`);
const binaries = resolve(root, "src-tauri/binaries");
mkdirSync(binaries, { recursive: true });
copyFileSync(source, resolve(binaries, "wallpaper-live-host-x86_64-pc-windows-msvc.exe"));
