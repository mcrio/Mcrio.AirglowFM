import assert from "node:assert/strict";
import { test } from "node:test";
import { clampOffset, edgeScrollSpeed, moveItem, shiftFor } from "../src/lib/reorder.ts";

test("moves an item up, down and to the ends without touching the original", () => {
  const list = ["a", "b", "c", "d"];
  assert.deepEqual(moveItem(list, 0, 2), ["b", "c", "a", "d"]);
  assert.deepEqual(moveItem(list, 3, 1), ["a", "d", "b", "c"]);
  assert.deepEqual(moveItem(list, 1, 99), ["a", "c", "d", "b"]);
  assert.deepEqual(moveItem(list, 1, -5), ["b", "a", "c", "d"]);
  assert.deepEqual(moveItem(list, -1, 2), list);
  assert.deepEqual(list, ["a", "b", "c", "d"]);
});

test("the rows' shifts while dragging match the order after the drop", () => {
  const list = [0, 1, 2, 3, 4];
  for (const from of list) {
    for (const to of list) {
      const after = moveItem(list, from, to);
      for (const i of list) if (i !== from) assert.equal(after.indexOf(i), i + shiftFor(i, from, to));
    }
  }
});

test("a dragged row stays between the first and last place", () => {
  assert.equal(clampOffset(-500, 1, 4, 56), -56);
  assert.equal(clampOffset(500, 1, 4, 56), 112);
  assert.equal(clampOffset(30, 1, 4, 56), 30);
});

test("the list scrolls only near its edges", () => {
  assert.equal(edgeScrollSpeed(300, 100, 500), 0);
  assert.equal(edgeScrollSpeed(122, 100, 500), -300);
  assert.equal(edgeScrollSpeed(50, 100, 500), -600);
  assert.equal(edgeScrollSpeed(700, 100, 500), 600);
});
