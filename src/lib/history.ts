/** Song history rules, free of Vue and Tauri so `tests/history.test.mjs` can run them. */

/** What a history row needs of a station. */
export interface HistoryStation {
  stationuuid: string;
  name: string;
  favicon: string;
}

export interface HistoryEntry {
  id: string;
  /** When it was first heard, in ms since the epoch. */
  at: number;
  station: HistoryStation;
  /** The title line as the station sent it; null for a station that sent no song info. */
  line: string | null;
}

export const MAX_HISTORY = 500;
/** The same song on the same station within this time is one listen (stop and play, reconnects). */
export const SAME_LISTEN_MS = 15 * 60_000;

/** The title line to keep, or null when it says nothing about a song: no letters or digits (" - "),
 *  or only the station's own name. */
export function songLine(raw: string | null | undefined, stationName: string): string | null {
  const line = raw?.replace(/\s+/g, " ").trim() ?? "";
  if (!/[\p{L}\p{N}]/u.test(line)) return null;
  const plain = (s: string) => s.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");
  return plain(line) === plain(stationName) ? null : line;
}

/** Splits "Artist - Title" at the first spaced dash. Anything else is shown whole as the title. */
export function splitLine(line: string): { artist: string | null; title: string } {
  const m = /^(.*?\S)\s+[-–—]\s+(\S.*)$/u.exec(line);
  return m ? { artist: m[1], title: m[2] } : { artist: null, title: line };
}

/** Adds an entry at the top, or returns the same list when it repeats the newest one. */
export function addEntry(list: HistoryEntry[], entry: HistoryEntry): HistoryEntry[] {
  const newest = list[0];
  if (
    newest &&
    newest.station.stationuuid === entry.station.stationuuid &&
    newest.line === entry.line &&
    Math.abs(entry.at - newest.at) < SAME_LISTEN_MS
  ) {
    return list;
  }
  return [entry, ...list].slice(0, MAX_HISTORY);
}

/** Groups entries by local calendar day, keeping their order. */
export function groupByDay(list: HistoryEntry[]): { day: number; entries: HistoryEntry[] }[] {
  const days: { day: number; entries: HistoryEntry[] }[] = [];
  for (const e of list) {
    const day = startOfDay(e.at);
    const last = days[days.length - 1];
    if (last?.day === day) last.entries.push(e);
    else days.push({ day, entries: [e] });
  }
  return days;
}

/** "Today", "Yesterday", or the date, in the UI language. */
export function dayLabel(day: number, now: number, locale: string): string {
  const ago = Math.round((startOfDay(now) - day) / 86_400_000);
  let label: string;
  if (ago === 0 || ago === 1) {
    label = new Intl.RelativeTimeFormat(locale, { numeric: "auto" }).format(-ago, "day");
  } else {
    const sameYear = new Date(day).getFullYear() === new Date(now).getFullYear();
    label = new Date(day).toLocaleDateString(locale, {
      weekday: "long",
      day: "numeric",
      month: "long",
      year: sameYear ? undefined : "numeric",
    });
  }
  return label.charAt(0).toLocaleUpperCase(locale) + label.slice(1);
}

export function searchUrl(line: string): string {
  return `https://www.google.com/search?q=${encodeURIComponent(line)}`;
}

/** Drops anything in the saved file that isn't a usable entry. */
export function normalizeHistory(saved: unknown): HistoryEntry[] {
  if (!Array.isArray(saved)) return [];
  return saved
    .filter(
      (e): e is HistoryEntry =>
        typeof e?.id === "string" &&
        Number.isFinite(e.at) &&
        typeof e.station?.stationuuid === "string" &&
        typeof e.station.name === "string" &&
        (e.line === null || typeof e.line === "string"),
    )
    .slice(0, MAX_HISTORY);
}

function startOfDay(at: number): number {
  return new Date(at).setHours(0, 0, 0, 0);
}
