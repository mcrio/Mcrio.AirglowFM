import { defineStore } from "pinia";
import { ref, watch } from "vue";
import { i18n } from "../i18n";
import { api, onStartupLaunch } from "../lib/api";
import { settingsFile } from "../lib/persist";
import { usePlayerStore } from "./player";
import { useScheduleStore } from "./schedule";

/** At sign-in the network or the sound system may not be up yet, so a failed start is tried again. */
const RETRY_EVERY_MS = 10_000;
const RETRY_FOR_MS = 5 * 60_000;

/** "Play when the computer starts": the system opens the app at sign-in and the last station plays.
 *  Off by default. With the weekly schedule on, it plays only in the scheduled hours. The system's own startup entry decides whether it is on (the user can also turn
 *  it off there); the saved copy is for Flatpak, where the system can't be asked. */
export const useStartupStore = defineStore("startup", () => {
  const enabled = ref(false);
  /** Why the last change failed, as the backend put it. */
  const error = ref<string | null>(null);
  let busy = false;

  async function init() {
    const saved = (await settingsFile.get<boolean>("playOnStartup")) === true;
    enabled.value = (await api.startupEnabled()) ?? saved;
    await onStartupLaunch(() => void playIfLaunchedAtStartup());
    await playIfLaunchedAtStartup();
  }

  async function playIfLaunchedAtStartup() {
    const launched = await api.takeStartupLaunch();
    const player = usePlayerStore();
    if (!launched || !enabled.value || player.isActive || !player.station) return;
    if (!useScheduleStore().allowsStartup()) return;
    const { stationuuid } = player.station;
    const giveUpAt = Date.now() + RETRY_FOR_MS;
    let timer: ReturnType<typeof setTimeout> | undefined;
    // Ends once the station plays, or as soon as the user stops it or picks another one.
    const unwatch = watch(
      () => [player.state, player.station?.stationuuid] as const,
      ([state, uuid]) => {
        clearTimeout(timer);
        if (uuid !== stationuuid || state === "playing" || state === "stopped" || Date.now() > giveUpAt) {
          unwatch();
        } else if (state === "error") {
          timer = setTimeout(() => void player.togglePlay(), RETRY_EVERY_MS);
        }
      },
    );
    await player.togglePlay();
  }

  async function set(on: boolean) {
    // The desktop may be asking the user about the previous change.
    if (busy) return;
    busy = true;
    error.value = null;
    try {
      await api.setStartupEnabled(on, i18n.global.t("settings.playOnStartupHint"));
      enabled.value = on;
      void settingsFile.set("playOnStartup", on);
    } catch (e) {
      error.value = String(e);
    } finally {
      busy = false;
    }
  }

  return { enabled, error, init, set };
});
