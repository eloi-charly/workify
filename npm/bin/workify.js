#!/usr/bin/env node
const fs = require("fs");
const path = require("path");
const crypto = require("crypto");
const { spawn } = require("child_process");
const { unzipSync } = require("fflate");
const { version } = require("../package.json");

const TARGETS = {
  "win32-x64": { target: "x86_64-pc-windows-msvc", exe: "workify.exe" },
  "linux-x64": { target: "x86_64-unknown-linux-gnu", exe: "workify" },
  "darwin-arm64": { target: "aarch64-apple-darwin", exe: "workify" },
};

async function download(url) {
  const res = await fetch(url);
  if (!res.ok) {
    throw new Error(`Download failed (${res.status}) : ${url}`);
  }
  return Buffer.from(await res.arrayBuffer());
}

// No postinstall script (blocked by default in recent npm) :
// the binary is downloaded on first run instead.
async function ensureBinary() {
  const key = `${process.platform}-${process.arch}`;
  const entry = TARGETS[key];
  if (!entry) {
    throw new Error(
      `Unsupported platform : ${key}. ` +
        `Supported : ${Object.keys(TARGETS).join(", ")}.`
    );
  }

  const dest = path.join(__dirname, entry.exe);
  if (fs.existsSync(dest)) {
    return dest;
  }

  const asset = `workify-${version}-${entry.target}.zip`;
  const base = `https://github.com/eloi-charly/workify/releases/download/v${version}`;

  console.error(`Downloading workify v${version} (${asset})...`);
  const zip = await download(`${base}/${asset}`);

  const sums = (await download(`${base}/SHA256SUMS.txt`)).toString("utf8");
  const expected = sums
    .split(/\r?\n/)
    .map((line) => line.trim().split(/\s+/))
    .find(([, name]) => name === asset)?.[0];
  if (!expected) {
    throw new Error(`No checksum found for ${asset} in SHA256SUMS.txt`);
  }
  const actual = crypto.createHash("sha256").update(zip).digest("hex");
  if (actual !== expected) {
    throw new Error(
      `Checksum mismatch for ${asset} : expected ${expected}, got ${actual}`
    );
  }

  const data = unzipSync(new Uint8Array(zip))[entry.exe];
  if (!data) {
    throw new Error(`${entry.exe} not found in ${asset}`);
  }

  const tmp = `${dest}.tmp`;
  fs.writeFileSync(tmp, Buffer.from(data));
  fs.renameSync(tmp, dest);
  if (process.platform !== "win32") {
    fs.chmodSync(dest, 0o755);
  }
  return dest;
}

main().catch((err) => {
  console.error(err.message);
  process.exit(1);
});

async function main() {
  const binary = await ensureBinary();
  const child = spawn(binary, process.argv.slice(2), { stdio: "inherit" });
  child.on("error", (err) => {
    console.error(err.message);
    process.exit(1);
  });
  child.on("exit", (code, signal) => {
    if (signal) {
      process.kill(process.pid, signal);
    } else {
      process.exit(code ?? 0);
    }
  });
}
