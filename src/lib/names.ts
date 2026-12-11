/**
 * Country and language names in the UI language, from ISO codes. Radio Browser only has English
 * names, so these use the webview's `Intl.DisplayNames` and fall back to the API's name.
 */
import { i18n } from "../i18n";

const cache = new Map<string, Intl.DisplayNames | null>();

function displayNames(type: "region" | "language"): Intl.DisplayNames | null {
  const locale = i18n.global.locale.value;
  const key = `${type}:${locale}`;
  if (!cache.has(key)) {
    try {
      cache.set(key, new Intl.DisplayNames([locale], { type, fallback: "none" }));
    } catch {
      cache.set(key, null);
    }
  }
  return cache.get(key) ?? null;
}

function lookup(type: "region" | "language", code: string | null | undefined): string | undefined {
  const c = code?.trim();
  if (!c) return undefined;
  try {
    return displayNames(type)?.of(type === "region" ? c.toUpperCase() : c.toLowerCase()) ?? undefined;
  } catch {
    return undefined; // not a valid code
  }
}

function capitalize(s: string): string {
  return s.charAt(0).toLocaleUpperCase(i18n.global.locale.value) + s.slice(1);
}

/** "Deutschland" for DE in German; `fallback` (the API's English name) if the code is unknown. */
export function countryName(code: string | null | undefined, fallback = ""): string {
  return lookup("region", code) ?? fallback;
}

/** "Französisch" for fr in German; the API's name, capitalized, if the code is unknown. */
export function languageName(code: string | null | undefined, fallback = ""): string {
  return capitalize(lookup("language", code) ?? fallback);
}

/** A station's languages. `language` is the API's comma list of English names, `languagecodes` the
 *  matching ISO codes when the API has them all; otherwise the English names are shown. */
export function stationLanguages(language: string, languagecodes: string): string[] {
  const split = (s: string) =>
    s
      .split(",")
      .map((x) => x.trim())
      .filter(Boolean);
  const names = split(language);
  const codes = split(languagecodes);
  if (codes.length > 0 && codes.length === names.length) return names.map((n, i) => languageName(codes[i], n));
  return names.map((n) => languageName(undefined, n));
}
