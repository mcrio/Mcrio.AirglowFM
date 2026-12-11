#!/usr/bin/env node
// Collects the license of every Rust crate and npm package that ships in Airglow FM and writes
// src/generated/licenses.json, which the About screen shows under "Open-source licenses".
//
//   node scripts/gen-licenses.mjs           regenerate (run after changing dependencies)
//   node scripts/gen-licenses.mjs --check   exit 1 if the committed file is out of date (CI)
//
// Rust: normal (not dev or build) dependencies reachable from the app crate, for every target
// platform, read from `cargo metadata`. npm: the non-dev packages in package-lock.json. License
// files are copied from each package as published (LICENSE*, LICENCE*, COPYING*, NOTICE*), and
// identical texts are stored once. Needs crate sources on disk (`cargo fetch`) and `npm ci`.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const out = join(root, "src/generated/licenses.json");
const check = process.argv.includes("--check");

const LICENSE_FILE = /^(licen[cs]e|copying|notice)([-._].*)?$/i;

/** License files at the top of a package directory, sorted for stable output. */
function licenseFiles(dir) {
  if (!existsSync(dir)) return [];
  return readdirSync(dir)
    .filter((f) => LICENSE_FILE.test(f) && statSync(join(dir, f)).isFile())
    .sort()
    .map((f) => readFileSync(join(dir, f), "utf8").replace(/\r\n/g, "\n").trim())
    .filter(Boolean);
}

const texts = new Map(); // hash -> text
function addText(text) {
  const id = createHash("sha256").update(text).digest("hex").slice(0, 12);
  texts.set(id, text);
  return id;
}

function cleanRepo(url) {
  if (!url) return "";
  return url.replace(/^git\+/, "").replace(/^git:\/\//, "https://").replace(/\.git$/, "");
}

const packages = [];

// --- Rust ---
const meta = JSON.parse(
  execFileSync("cargo", ["metadata", "--format-version", "1", "--locked"], {
    cwd: join(root, "src-tauri"),
    maxBuffer: 256 * 1024 * 1024,
    encoding: "utf8",
  }),
);
const byId = new Map(meta.packages.map((p) => [p.id, p]));
const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
const rootId = meta.resolve.root;
const seen = new Set();
const stack = [rootId];
while (stack.length) {
  const id = stack.pop();
  if (seen.has(id)) continue;
  seen.add(id);
  for (const d of nodes.get(id).deps) {
    if (d.dep_kinds.some((k) => k.kind === null)) stack.push(d.pkg);
  }
}
seen.delete(rootId);
for (const id of seen) {
  const p = byId.get(id);
  const dir = dirname(p.manifest_path);
  const files = licenseFiles(dir);
  if (p.license_file && files.length === 0) {
    const f = join(dir, p.license_file);
    if (existsSync(f)) files.push(readFileSync(f, "utf8").replace(/\r\n/g, "\n").trim());
  }
  packages.push({
    name: p.name,
    version: p.version,
    kind: "rust",
    license: p.license ?? (p.license_file ? "See license file" : "Unknown"),
    repository: cleanRepo(p.repository ?? p.homepage ?? ""),
    texts: files.map(addText),
  });
}

// --- npm ---
const lock = JSON.parse(readFileSync(join(root, "package-lock.json"), "utf8"));
for (const [path, info] of Object.entries(lock.packages)) {
  if (!path || info.dev || info.devOptional) continue;
  const dir = join(root, path);
  const pkgJson = existsSync(join(dir, "package.json")) ? JSON.parse(readFileSync(join(dir, "package.json"), "utf8")) : {};
  const repo = typeof pkgJson.repository === "string" ? pkgJson.repository : pkgJson.repository?.url;
  packages.push({
    name: path.replace(/^.*node_modules\//, ""),
    version: info.version,
    kind: "npm",
    license: info.license ?? pkgJson.license ?? "Unknown",
    repository: cleanRepo(repo ?? pkgJson.homepage ?? ""),
    texts: licenseFiles(dir).map(addText),
  });
}

// --- Bundled by hand: FDK AAC (compiled into fdk-aac-sys; its notice is ours to ship) ---
packages.push({
  name: "Fraunhofer FDK AAC",
  version: "",
  kind: "native",
  license: "FDK AAC license",
  repository: "https://github.com/mstorsjo/fdk-aac",
  texts: [addText(readFileSync(join(root, "licenses/FDK-AAC-NOTICE.txt"), "utf8").replace(/\r\n/g, "\n").trim())],
});

packages.sort((a, b) => a.name.localeCompare(b.name, "en") || a.version.localeCompare(b.version, "en"));
const json = `${JSON.stringify({ packages, texts: Object.fromEntries([...texts].sort()) }, null, 0)}\n`;

if (check) {
  const current = existsSync(out) ? readFileSync(out, "utf8") : "";
  if (current !== json) {
    console.error("src/generated/licenses.json is out of date. Run: node scripts/gen-licenses.mjs");
    process.exit(1);
  }
  console.log(`licenses.json is up to date (${packages.length} packages).`);
} else {
  mkdirSync(dirname(out), { recursive: true });
  writeFileSync(out, json);
  console.log(`Wrote ${packages.length} packages, ${texts.size} distinct license texts.`);
}
