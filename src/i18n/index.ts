/**
 * UI translations (vue-i18n, Composition API). English is the source: add a key to
 * `src/locales/en.json` first, then to every other locale (`npm run check:i18n` lists gaps).
 * The JSON files are precompiled at build time by @intlify/unplugin-vue-i18n, so the runtime
 * needs no message compiler (and no `eval`, which the CSP forbids).
 */
import { createI18n } from "vue-i18n";
import de from "../locales/de.json";
import en from "../locales/en.json";
import es from "../locales/es.json";
import fr from "../locales/fr.json";
import hr from "../locales/hr.json";
import it from "../locales/it.json";
import ja from "../locales/ja.json";
import pl from "../locales/pl.json";
import ptBR from "../locales/pt-BR.json";
import ru from "../locales/ru.json";
import srCyrl from "../locales/sr-Cyrl.json";
import srLatn from "../locales/sr-Latn.json";
import tr from "../locales/tr.json";
import zhCN from "../locales/zh-CN.json";

export type MessageSchema = typeof en;

const messages = {
  de,
  en,
  es,
  fr,
  hr,
  it,
  ja,
  pl,
  "pt-BR": ptBR,
  ru,
  "sr-Cyrl": srCyrl,
  "sr-Latn": srLatn,
  tr,
  "zh-CN": zhCN,
} satisfies Record<string, MessageSchema>;

export type Locale = keyof typeof messages;
export const DEFAULT_LOCALE: Locale = "en";

/** Each language's name in its own language. No flags: a language isn't a country. */
const ENDONYMS: Record<Locale, string> = {
  de: "Deutsch",
  en: "English",
  es: "Español",
  fr: "Français",
  hr: "Hrvatski",
  it: "Italiano",
  ja: "日本語",
  pl: "Polski",
  "pt-BR": "Português (Brasil)",
  ru: "Русский",
  "sr-Cyrl": "Српски (ћирилица)",
  "sr-Latn": "Srpski (latinica)",
  tr: "Türkçe",
  "zh-CN": "中文（简体）",
};

/** Sorts as another name: Serbian in Cyrillic goes right after Serbian in Latin, not among the
 *  Cyrillic names at the end. */
const SORT_AS: Partial<Record<Locale, string>> = { "sr-Cyrl": `${ENDONYMS["sr-Latn"]}\u{10FFFF}` };

/** Alphabetical by endonym with the root collation, so the order is the same whatever the UI
 *  language is: Latin script first (with both Serbian scripts together), then Cyrillic, then
 *  Chinese and Japanese. */
export const LANGUAGES: { code: Locale; name: string }[] = (Object.keys(ENDONYMS) as Locale[])
  .map((code) => ({ code, name: ENDONYMS[code], key: SORT_AS[code] ?? ENDONYMS[code] }))
  .sort((a, b) => a.key.localeCompare(b.key, "und"))
  .map(({ code, name }) => ({ code, name }));

export function endonym(code: Locale): string {
  return ENDONYMS[code];
}

export function isLocale(value: unknown): value is Locale {
  return typeof value === "string" && Object.prototype.hasOwnProperty.call(messages, value);
}

/**
 * The best supported locale for the system's preferred languages (BCP 47 tags, most preferred
 * first), or English. Serbian without a script is Cyrillic (the official script) unless the
 * region is Montenegro; Bosnian goes to Croatian (same ijekavian standard, Latin script);
 * Portuguese from anywhere gets the Brazilian translation. Chinese in Traditional script has no
 * translation of its own and falls through to the next preferred language.
 */
export function matchLocale(tags: readonly string[]): Locale {
  for (const tag of tags) {
    let loc: Intl.Locale;
    try {
      loc = new Intl.Locale(tag.replace(/_/g, "-")).maximize();
    } catch {
      continue;
    }
    const { language, script, region } = loc;
    switch (language) {
      case "sr":
        return script === "Latn" || region === "ME" ? "sr-Latn" : "sr-Cyrl";
      case "bs":
        return script === "Cyrl" ? "sr-Cyrl" : "hr";
      case "cnr":
        return "sr-Latn";
      case "pt":
        return "pt-BR";
      case "zh":
        if (script === "Hans") return "zh-CN";
        continue;
      default:
        if (isLocale(language)) return language;
    }
  }
  return DEFAULT_LOCALE;
}

export const i18n = createI18n<[MessageSchema], Locale, false>({
  legacy: false,
  locale: DEFAULT_LOCALE,
  fallbackLocale: DEFAULT_LOCALE,
  messages,
  // Station names, tags and error details are data, not markup.
  escapeParameter: false,
  missingWarn: import.meta.env.DEV,
  fallbackWarn: false,
});

/** Switches the UI language. `lang` on <html> also makes CSS uppercase right for Turkish (İ). */
export function applyLocale(code: Locale) {
  i18n.global.locale.value = code;
  document.documentElement.lang = code;
}

declare module "vue-i18n" {
  // Typed keys for t() everywhere.
  // eslint-disable-next-line @typescript-eslint/no-empty-object-type
  export interface DefineLocaleMessage extends MessageSchema {}
}
