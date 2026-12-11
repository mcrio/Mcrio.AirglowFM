/**
 * The user's own country and language, from the system's preferred languages (BCP 47 tags such as
 * "sr-Latn-RS" or "de-AT"). Browse pins them first among countries and languages.
 */
import { api } from "./api";

export interface SystemPlace {
  /** ISO 3166-1 alpha-2, upper case ("DE"), or null if no tag names a region. */
  region: string | null;
  /** ISO 639 code, lower case ("de"), or null. */
  language: string | null;
}

function parse(tag: string): Intl.Locale | null {
  try {
    return new Intl.Locale(tag.replace(/_/g, "-"));
  } catch {
    return null;
  }
}

/** A region the user set explicitly wins over one guessed from the language ("en" alone is not the US). */
export function placeFromTags(tags: readonly string[]): SystemPlace {
  const locales = tags.map(parse).filter((l): l is Intl.Locale => l !== null && l.language !== "und");
  const first = locales[0];
  const explicit = locales.find((l) => l.region && /^[A-Z]{2}$/.test(l.region))?.region;
  let region = explicit ?? null;
  if (!region && first) {
    const guessed = first.maximize().region;
    // Languages spoken across many countries give a misleading guess.
    if (guessed && !["en", "es", "fr", "ar", "pt"].includes(first.language)) region = guessed;
  }
  return { region, language: first?.language ?? null };
}

let cached: Promise<SystemPlace> | null = null;

export function systemPlace(): Promise<SystemPlace> {
  cached ??= api
    .systemLocales()
    .catch(() => [] as string[])
    // The webview's languages are the fallback: on macOS it reports English for unlocalized apps.
    .then((system) => placeFromTags([...system, ...navigator.languages]));
  return cached;
}
