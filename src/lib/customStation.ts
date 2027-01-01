/** Stations the user adds by URL, free of Vue and Tauri so `tests/customStation.test.mjs` can run it.
 *  They live only in the favorites: not in the Radio Browser directory, so no clicks, votes or checks. */
import type { Station } from "./types";

/** Keep in step with `CUSTOM_ID_PREFIX` in `commands.rs`. */
const ID_PREFIX = "custom-";

export function isCustom(station: Pick<Station, "stationuuid"> | null | undefined): boolean {
  return !!station?.stationuuid.startsWith(ID_PREFIX);
}

/** What the user typed as a full http(s) link, or null. Links are often passed around without "http://". */
export function normalizeLink(text: string): string | null {
  const typed = text.trim();
  if (!typed || /\s/.test(typed)) return null;
  const link = /^[a-z][a-z0-9+.-]*:\/\//i.test(typed) ? typed : `http://${typed}`;
  try {
    const url = new URL(link);
    return url.protocol === "http:" || url.protocol === "https:" ? url.href : null;
  } catch {
    return null;
  }
}

/** Whether a search text is a link rather than a station's name. */
export function looksLikeLink(text: string): boolean {
  return /^https?:\/\/\S+$/i.test(text.trim());
}

/** The saved station that already plays this link, if any. */
export function findByLink(stations: Station[], link: string): Station | undefined {
  return stations.find((s) => [s.url, s.url_resolved].some((url) => url && normalizeLink(url) === link));
}

export function createCustomStation(fields: Pick<Station, "name" | "url" | "codec" | "bitrate">): Station {
  // Not crypto.randomUUID(): it needs a secure context, which not every webview grants the app's own scheme.
  const id = Array.from(crypto.getRandomValues(new Uint8Array(16)), (b) => b.toString(16).padStart(2, "0")).join("");
  return {
    stationuuid: ID_PREFIX + id,
    url_resolved: "",
    homepage: "",
    favicon: "",
    tags: "",
    country: "",
    countrycode: "",
    state: "",
    language: "",
    languagecodes: "",
    votes: 0,
    hls: 0,
    lastcheckok: 1,
    lastchecktime_iso8601: "",
    clickcount: 0,
    clicktrend: 0,
    ...fields,
  };
}
