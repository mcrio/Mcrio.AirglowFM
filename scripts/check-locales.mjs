#!/usr/bin/env node
// Checks every src/locales/*.json against en.json: same keys, same {placeholders}, no "|"
// (vue-i18n's plural separator), and sr-Cyrl.json up to date with sr-Latn.json.
// Run: npm run check:i18n
import { execFileSync } from "node:child_process";
import { readdirSync, readFileSync, statSync } from "node:fs";

const dir = new URL("../src/locales/", import.meta.url);
const read = (f) => JSON.parse(readFileSync(new URL(f, dir), "utf8"));

function flatten(obj, prefix = "") {
  return Object.entries(obj).flatMap(([k, v]) =>
    typeof v === "string" ? [[prefix + k, v]] : flatten(v, `${prefix}${k}.`),
  );
}
const placeholders = (s) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join(",");

const en = new Map(flatten(read("en.json")));
const problems = [];
for (const file of readdirSync(dir).filter((f) => f.endsWith(".json") && f !== "en.json")) {
  const msgs = new Map(flatten(read(file)));
  for (const [key, source] of en) {
    const text = msgs.get(key);
    if (text === undefined) problems.push(`${file}: missing ${key}`);
    else if (!text.trim()) problems.push(`${file}: empty ${key}`);
    else if (placeholders(text) !== placeholders(source))
      problems.push(`${file}: ${key} has {${placeholders(text)}}, English has {${placeholders(source)}}`);
  }
  for (const [key, text] of msgs) {
    if (!en.has(key)) problems.push(`${file}: unused ${key}`);
    if (text.includes("|")) problems.push(`${file}: ${key} contains "|"`);
  }
}

// Every literal key the code passes to t() must exist in English.
function sources(d) {
  return readdirSync(d).flatMap((f) => {
    const p = new URL(f, d);
    if (statSync(p).isDirectory()) return sources(new URL(`${f}/`, d));
    return /\.(vue|ts)$/.test(f) ? [p] : [];
  });
}
for (const file of sources(new URL("../src/", import.meta.url))) {
  const code = readFileSync(file, "utf8");
  for (const [, key] of code.matchAll(/\bt\(\s*["'`]([\w.]+)["'`]/g))
    if (!en.has(key)) problems.push(`${file.pathname.replace(/.*\/src\//, "src/")}: unknown key ${key}`);
}

const cyrl = readFileSync(new URL("sr-Cyrl.json", dir), "utf8");
execFileSync(process.execPath, [new URL("./sr-latn-to-cyrl.mjs", import.meta.url).pathname]);
if (readFileSync(new URL("sr-Cyrl.json", dir), "utf8") !== cyrl)
  problems.push("sr-Cyrl.json was out of date with sr-Latn.json and has been regenerated");

if (problems.length) {
  console.error(problems.join("\n"));
  process.exit(1);
}
console.log(`Locales OK: ${en.size} messages each.`);
