import assert from "node:assert/strict";
import { test } from "node:test";
import { bumpChangelog, bumpJson, bumpMetainfo, nextVersion, summarize } from "../scripts/bump-version.mjs";

const LINK = "https://example.com/releases/tag/v";
const changelog = (notes) =>
  `# Changelog\n\n## [Unreleased]\n\n${notes}## [1.1.0] - 2026-12-11\n\n- Old.\n\n[1.1.0]: ${LINK}1.1.0\n[1.0.0]: ${LINK}1.0.0\n`;

test("raises the chosen part and resets the lower ones", () => {
  assert.equal(nextVersion("1.9.3", "patch"), "1.9.4");
  assert.equal(nextVersion("1.9.3", "minor"), "1.10.0");
  assert.equal(nextVersion("1.9.3", "major"), "2.0.0");
  assert.throws(() => nextVersion("1.9.3", undefined), /Usage/);
  assert.throws(() => nextVersion("1.9.3-beta", "patch"), /1\.2\.3/);
});

test("sets both versions in the lock file and leaves dependencies alone", () => {
  const lock = { version: "1.1.0", packages: { "": { version: "1.1.0" }, "node_modules/a": { version: "1.1.0" } } };
  const result = JSON.parse(bumpJson(JSON.stringify(lock), "1.2.0"));
  assert.equal(result.version, "1.2.0");
  assert.equal(result.packages[""].version, "1.2.0");
  assert.equal(result.packages["node_modules/a"].version, "1.1.0");
});

test("moves the unreleased notes under the new version and adds its link", () => {
  const result = bumpChangelog(changelog("### Added\n\n- New.\n\n"), "1.2.0", "2027-01-02");
  assert.equal(result.notes, "### Added\n\n- New.");
  assert.equal(
    result.changelog,
    changelog("## [1.2.0] - 2027-01-02\n\n### Added\n\n- New.\n\n").replace(
      "[1.1.0]: ",
      `[1.2.0]: ${LINK}1.2.0\n[1.1.0]: `,
    ),
  );
});

test("refuses a release without notes", () => {
  assert.throws(() => bumpChangelog(changelog(""), "1.2.0", "2027-01-02"), /nothing under/);
});

test("writes the first sentence of each entry into the metainfo", () => {
  const items = summarize(
    "### Added\n\n- Takes a `.pls` or\n  .m3u link & more. Second sentence.\n- No full stop\n\n### Fixed\n\n- A [link](https://a.b).",
  );
  assert.deepEqual(items, ["Takes a .pls or .m3u link & more", "No full stop", "A link"]);
  const xml = bumpMetainfo("  <releases>\n    <release/>\n  </releases>\n", "1.2.0", "2027-01-02", items);
  assert.match(xml, /<releases>\n {4}<release version="1\.2\.0" date="2027-01-02">/);
  assert.match(xml, /<li>Takes a \.pls or \.m3u link &amp; more<\/li>/);
  assert.match(xml, /<\/release>\n {4}<release\/>/);
});
