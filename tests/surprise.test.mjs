import assert from "node:assert/strict";
import { test } from "node:test";
import { pickSurprise } from "../src/lib/surprise.ts";

const list = ["a", "b", "c"].map((stationuuid) => ({ stationuuid }));
/** Every station that can come up. */
const possible = (stations, current, seen = []) =>
  new Set([0, 0.34, 0.5, 0.67, 0.999].map((r) => pickSurprise(stations, current, new Set(seen), () => r)?.stationuuid));

test("any station can come up when nothing plays", () => {
  assert.deepEqual(possible(list, null), new Set(["a", "b", "c"]));
});

test("the current station is not repeated", () => {
  assert.deepEqual(possible(list, "a"), new Set(["b", "c"]));
});

test("stations already picked wait until the others have had a turn", () => {
  assert.deepEqual(possible(list, "a", ["a", "b"]), new Set(["c"]));
  assert.deepEqual(possible(list, "c", ["a", "b", "c"]), new Set(["a", "b"]));
});

test("a single station is picked even if it is the current one; an empty list gives null", () => {
  assert.deepEqual(possible(list.slice(0, 1), "a", ["a"]), new Set(["a"]));
  assert.equal(pickSurprise([], null, new Set()), null);
});
