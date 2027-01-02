#!/usr/bin/env node
// Prepares a release: raises the version and updates every file that has to agree on it.
//
//   npm run bump patch    1.1.0 -> 1.1.1
//   npm run bump minor    1.1.0 -> 1.2.0
//   npm run bump major    1.1.0 -> 2.0.0
//
// package.json, package-lock.json   the version (Tauri, the UI and Rust read it from package.json)
// CHANGELOG.md                      "Unreleased" becomes the new version with today's date
// flatpak/*.metainfo.xml            a <release> whose list is the first sentence of each changelog entry
//
// It only edits files: no commit, no tag (the tag must be on the merged commit, see README.md).
import { readFileSync, realpathSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const METAINFO = "flatpak/rs.trimedia.apps.airglow_fm.metainfo.xml";

export function nextVersion(version, part) {
  const match = /^(\d+)\.(\d+)\.(\d+)$/.exec(version);
  if (!match) throw new Error(`The current version "${version}" is not in the form 1.2.3.`);
  const [major, minor, patch] = match.slice(1).map(Number);
  if (part === "major") return `${major + 1}.0.0`;
  if (part === "minor") return `${major}.${minor + 1}.0`;
  if (part === "patch") return `${major}.${minor}.${patch + 1}`;
  throw new Error("Usage: npm run bump <major|minor|patch>");
}

/** Sets the version in the text of package.json or package-lock.json. */
export function bumpJson(text, version) {
  const json = JSON.parse(text);
  json.version = version;
  if (json.packages) json.packages[""].version = version;
  return `${JSON.stringify(json, null, 2)}\n`;
}

/** Turns "Unreleased" into the new version, leaves an empty one above it and adds the release link. */
export function bumpChangelog(text, version, date) {
  const heading = "## [Unreleased]\n";
  const start = text.indexOf(heading);
  if (start < 0) throw new Error('CHANGELOG.md has no "## [Unreleased]" heading.');
  const rest = text.slice(start + heading.length);
  const end = rest.search(/^(## |\[[^\]]+\]: )/m);
  const notes = (end < 0 ? rest : rest.slice(0, end)).trim();
  if (!/^- /m.test(notes)) {
    throw new Error('CHANGELOG.md has nothing under "Unreleased". Add what changed there first.');
  }
  const link = /^\[[^\]]+\]: (.*\/v)\d+\.\d+\.\d+$/m;
  if (!link.test(rest)) throw new Error("CHANGELOG.md has no release link at the bottom to copy.");
  const changelog =
    text.slice(0, start) +
    `${heading}\n## [${version}] - ${date}\n` +
    rest.replace(link, (line, url) => `[${version}]: ${url}${version}\n${line}`);
  return { changelog, notes };
}

/** The first sentence of each top-level changelog entry, as plain text. */
export function summarize(notes) {
  return notes
    .split(/^(?=- |#)/m)
    .filter((entry) => entry.startsWith("- "))
    .map((entry) => {
      const text = entry
        .slice(2)
        .replace(/\s+/g, " ")
        .replace(/\[([^\]]+)\]\([^)]+\)/g, "$1")
        .replace(/[`*]/g, "")
        .trim();
      return (/^.*?[.!?](?=\s|$)/.exec(text)?.[0] ?? text).replace(/\.$/, "");
    });
}

export function bumpMetainfo(text, version, date, items) {
  const open = "  <releases>\n";
  if (!text.includes(open)) throw new Error(`${METAINFO} has no <releases> list.`);
  const escape = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  const release = [
    `    <release version="${version}" date="${date}">`,
    "      <description>",
    "        <ul>",
    ...items.map((item) => `          <li>${escape(item)}</li>`),
    "        </ul>",
    "      </description>",
    "    </release>",
    "",
  ].join("\n");
  return text.replace(open, () => open + release);
}

function main() {
  const root = join(dirname(fileURLToPath(import.meta.url)), "..");
  // Git may check files out with CRLF on Windows; work on LF and write back what was there.
  const crlf = new Set();
  const read = (file) => {
    const text = readFileSync(join(root, file), "utf8");
    if (text.includes("\r\n")) crlf.add(file);
    return text.replace(/\r\n/g, "\n");
  };

  const packageJson = read("package.json");
  const current = JSON.parse(packageJson).version;
  const version = nextVersion(current, process.argv[2]);
  const now = new Date();
  const two = (n) => String(n).padStart(2, "0");
  const date = `${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())}`;
  const { changelog, notes } = bumpChangelog(read("CHANGELOG.md"), version, date);

  // Everything is worked out before the first write, so an error leaves no half-done bump.
  const files = {
    "package.json": bumpJson(packageJson, version),
    "package-lock.json": bumpJson(read("package-lock.json"), version),
    "CHANGELOG.md": changelog,
    [METAINFO]: bumpMetainfo(read(METAINFO), version, date, summarize(notes)),
  };
  for (const [file, text] of Object.entries(files)) {
    writeFileSync(join(root, file), crlf.has(file) ? text.replace(/\n/g, "\r\n") : text);
  }

  console.log(`${current} -> ${version}

Updated ${Object.keys(files).join(", ")}

Next:
  1. Shorten the new <release> in ${METAINFO}; it is the store text on Flathub.
  2. Commit and merge to main.
  3. On the merged commit: git tag v${version} && git push origin v${version}`);
}

if (process.argv[1] && realpathSync(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    main();
  } catch (error) {
    console.error(error.message);
    process.exit(1);
  }
}
