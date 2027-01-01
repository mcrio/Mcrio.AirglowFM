/** "Surprise me" on Browse: which station to play from a random page of the current selection. Pure. */

/** Prefers stations not picked before (`seen`), and never repeats the current one if there is another. */
export function pickSurprise<T extends { stationuuid: string }>(
  stations: readonly T[],
  current: string | null,
  seen: ReadonlySet<string>,
  random: () => number = Math.random,
): T | null {
  const others = stations.filter((s) => s.stationuuid !== current);
  const fresh = others.filter((s) => !seen.has(s.stationuuid));
  const pool = fresh.length ? fresh : others.length ? others : stations;
  return pool[Math.floor(random() * pool.length)] ?? null;
}
