import assert from "node:assert/strict";
import { test } from "node:test";
import { createCustomStation, findByLink, isCustom, looksLikeLink, normalizeLink } from "../src/lib/customStation.ts";

test("accepts http(s) links, with or without the scheme", () => {
  assert.equal(normalizeLink("  https://example.com/live.mp3 "), "https://example.com/live.mp3");
  assert.equal(normalizeLink("example.com:8000/live"), "http://example.com:8000/live");
  assert.equal(normalizeLink("http://example.com:8000/;stream.mp3"), "http://example.com:8000/;stream.mp3");
});

test("rejects everything else", () => {
  for (const text of ["", "  ", "radio paradise", "mms://example.com/live", "file:///etc/passwd", "http://"])
    assert.equal(normalizeLink(text), null, text);
});

test("tells a link from a station's name in the search box", () => {
  assert.ok(looksLikeLink(" https://example.com/live"));
  assert.ok(!looksLikeLink("radio.com"));
});

test("new stations get their own valid id", () => {
  const fields = { name: "My FM", url: "http://example.com/live", codec: "MP3", bitrate: 128 };
  const [a, b] = [createCustomStation(fields), createCustomStation(fields)];
  assert.notEqual(a.stationuuid, b.stationuuid);
  // What `favorites.rs` accepts on import.
  assert.match(a.stationuuid, /^custom-[0-9a-f]{32}$/);
  assert.ok(isCustom(a));
  assert.ok(!isCustom({ stationuuid: "9617a958-0601-11e8-ae97-52543be04c81" }));
  assert.ok(!isCustom(null));
});

test("finds a station by either of its links", () => {
  const own = createCustomStation({ name: "A", url: "http://a.example/live", codec: "MP3", bitrate: 0 });
  const listed = { ...own, stationuuid: "x", url: "http://b.example/listen.pls", url_resolved: "http://b.example" };
  assert.equal(findByLink([own, listed], "http://b.example/"), listed);
  assert.equal(findByLink([own, listed], "http://a.example/live"), own);
  assert.equal(findByLink([own, listed], "http://c.example/"), undefined);
});
