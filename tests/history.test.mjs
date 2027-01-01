import assert from "node:assert/strict";
import { test } from "node:test";
import {
  addEntry,
  dayLabel,
  groupByDay,
  MAX_HISTORY,
  normalizeHistory,
  searchUrl,
  songLine,
  splitLine,
} from "../src/lib/history.ts";

const at = (d, h = 12, m = 0) => new Date(2027, 0, d, h, m).getTime();
const station = (id) => ({ stationuuid: id, name: id, favicon: "" });
const entry = (id, time, line = "A - B", st = "s1") => ({ id, at: time, station: station(st), line });

test("lines without a song are dropped", () => {
  assert.equal(songLine("  Artist  -  Song ", "FIP"), "Artist - Song");
  for (const raw of [null, "", " - ", "FIP", "fip.", "- FIP -"]) assert.equal(songLine(raw, "FIP"), null);
});

test("artist and title split at the first spaced dash", () => {
  assert.deepEqual(splitLine("Jay-Z - 99 Problems"), { artist: "Jay-Z", title: "99 Problems" });
  assert.deepEqual(splitLine("A – B - Live"), { artist: "A", title: "B - Live" });
  assert.deepEqual(splitLine("The evening concert"), { artist: null, title: "The evening concert" });
});

test("a repeat soon after is one listen, later it is a new one", () => {
  const list = [entry("1", at(1, 12, 0))];
  assert.equal(addEntry(list, entry("2", at(1, 12, 10))), list);
  assert.equal(addEntry(list, entry("2", at(1, 12, 20))).length, 2);
  assert.equal(addEntry(list, entry("2", at(1, 12, 1), "A - B", "s2")).length, 2);
});

test("the list is capped and keeps the newest", () => {
  let list = [];
  for (let i = 0; i <= MAX_HISTORY; i++) list = addEntry(list, entry(String(i), at(1), `A - ${i}`));
  assert.equal(list.length, MAX_HISTORY);
  assert.equal(list[0].id, String(MAX_HISTORY));
});

test("days are grouped and labelled in the UI language", () => {
  const days = groupByDay([entry("3", at(12, 1)), entry("2", at(11, 23)), entry("1", at(11, 1))]);
  assert.deepEqual(
    days.map((d) => d.entries.length),
    [1, 2],
  );
  assert.equal(dayLabel(days[0].day, at(12), "en"), "Today");
  assert.equal(dayLabel(days[1].day, at(12), "de"), "Gestern");
  assert.equal(dayLabel(days[1].day, at(14), "en"), "Monday, January 11");
});

test("search links escape the title and bad saved data is dropped", () => {
  assert.equal(searchUrl("A & B - C?"), "https://www.google.com/search?q=A%20%26%20B%20-%20C%3F");
  assert.deepEqual(normalizeHistory({}), []);
  assert.equal(normalizeHistory([null, {}, entry("1", at(1)), entry("2", at(1), null)]).length, 2);
});
