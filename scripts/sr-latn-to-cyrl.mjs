#!/usr/bin/env node
// Writes src/locales/sr-Cyrl.json from sr-Latn.json (Serbian Latin → Cyrillic is one-to-one).
// Edit sr-Latn.json, then run: node scripts/sr-latn-to-cyrl.mjs
// Placeholders ({name}) and the words in KEEP stay in Latin script.
import { readFileSync, writeFileSync } from "node:fs";

const dir = new URL("../src/locales/", import.meta.url);
const KEEP = ["Airglow FM", "Radio Browser", "HLS", "LLM", "MIT", "URL", "http://", "https://", ".pls", ".m3u"];
const DIGRAPHS = { Lj: "Љ", LJ: "Љ", lj: "љ", Nj: "Њ", NJ: "Њ", nj: "њ", Dž: "Џ", DŽ: "Џ", dž: "џ" };
const LETTERS = Object.fromEntries(
  [..."ABCČĆDĐEFGHIJKLMNOPRSŠTUVZŽ"].map((c, i) => [c, [..."АБЦЧЋДЂЕФГХИЈКЛМНОПРСШТУВЗЖ"][i]]),
);
for (const [k, v] of Object.entries(LETTERS)) LETTERS[k.toLowerCase()] = v.toLowerCase();

function convertPlain(s) {
  let out = "";
  for (let i = 0; i < s.length; i++) {
    const pair = s.slice(i, i + 2);
    if (DIGRAPHS[pair]) {
      out += DIGRAPHS[pair];
      i++;
    } else {
      out += LETTERS[s[i]] ?? s[i];
    }
  }
  return out;
}

function convert(s) {
  const keep = new RegExp(`(\\{[^}]*\\}|${KEEP.map((k) => k.replace(/\./g, "\\.").replace(/ /g, "\\s")).join("|")})`);
  return s
    .split(keep)
    .map((part, i) => (i % 2 ? part : convertPlain(part)))
    .join("");
}

function walk(v) {
  if (typeof v === "string") return convert(v);
  return Object.fromEntries(Object.entries(v).map(([k, x]) => [k, walk(x)]));
}

const latn = JSON.parse(readFileSync(new URL("sr-Latn.json", dir), "utf8"));
writeFileSync(new URL("sr-Cyrl.json", dir), JSON.stringify(walk(latn), null, 2) + "\n");
