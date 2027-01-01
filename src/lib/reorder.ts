/** Rules for sorting the favorites by dragging, kept apart from the DOM. Tested by tests/reorder.test.mjs. */

/** A copy of `list` with the item at `from` moved to `to` (kept inside the list). */
export function moveItem<T>(list: readonly T[], from: number, to: number): T[] {
  const next = [...list];
  if (!(from in next)) return next;
  const [item] = next.splice(from, 1);
  next.splice(Math.max(0, Math.min(next.length, to)), 0, item);
  return next;
}

/** How far a row may be dragged: never above the first place or below the last one. */
export function clampOffset(offset: number, from: number, count: number, pitch: number): number {
  return Math.max(-from * pitch, Math.min((count - 1 - from) * pitch, offset));
}

/** Where row `index` stands, in places from its own, while row `from` is held over place `to`. */
export function shiftFor(index: number, from: number, to: number): -1 | 0 | 1 {
  if (index > from && index <= to) return -1;
  if (index < from && index >= to) return 1;
  return 0;
}

/** Scroll speed in px per second when the pointer is within `edge` px of the list's top or bottom,
 *  or past it: faster the closer it gets. Negative is up. */
export function edgeScrollSpeed(y: number, top: number, bottom: number, edge = 44, max = 600): number {
  const up = Math.min(1, (top + edge - y) / edge);
  const down = Math.min(1, (y - (bottom - edge)) / edge);
  if (up > 0 && up >= down) return -max * up;
  return down > 0 ? max * down : 0;
}
