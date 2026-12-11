import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { api } from "../lib/api";
import { settingsFile } from "../lib/persist";
import { applyLocale, isLocale, type Locale, matchLocale } from "../i18n";

/** "system" follows the OS language (see `matchLocale`); otherwise the user's pick. */
export type LanguageChoice = "system" | Locale;

/** UI language: follows the system until the user picks one on the Language screen. */
export const useLanguageStore = defineStore("language", () => {
  const choice = ref<LanguageChoice>("system");
  const systemLocale = ref<Locale>(matchLocale(navigator.languages));

  const active = computed<Locale>(() => (choice.value === "system" ? systemLocale.value : choice.value));

  /** Runs before the app mounts, so the first frame is already in the right language. */
  async function load() {
    const [saved, system] = await Promise.all([
      settingsFile.get<string>("language").catch(() => undefined),
      api.systemLocales().catch(() => [] as string[]),
    ]);
    // The webview's languages are the fallback: on macOS it reports English for unlocalized apps.
    systemLocale.value = matchLocale([...system, ...navigator.languages]);
    if (saved === "system" || isLocale(saved)) choice.value = saved;
    applyLocale(active.value);
  }

  function set(next: LanguageChoice) {
    choice.value = next;
    applyLocale(active.value);
    void settingsFile.set("language", next);
  }

  return { choice, systemLocale, active, load, set };
});
