import { defineStore } from "pinia";
import { computed, ref, watchEffect } from "vue";
import { settingsFile } from "../lib/persist";

export type ThemeMode = "system" | "light" | "dark";

/** Follows the system theme until the user picks Light or Dark in Settings (and again after "System"). */
export const useThemeStore = defineStore("theme", () => {
  const mode = ref<ThemeMode>("system");
  const media = window.matchMedia("(prefers-color-scheme: dark)");
  const systemDark = ref(media.matches);
  media.addEventListener("change", (e) => (systemDark.value = e.matches));

  const isDark = computed(() => (mode.value === "system" ? systemDark.value : mode.value === "dark"));

  watchEffect(() => document.documentElement.classList.toggle("dark", isDark.value));

  async function load() {
    const saved = await settingsFile.get<ThemeMode>("theme");
    if (saved === "light" || saved === "dark" || saved === "system") mode.value = saved;
  }

  function set(next: ThemeMode) {
    mode.value = next;
    void settingsFile.set("theme", next);
  }

  return { mode, isDark, load, set };
});
