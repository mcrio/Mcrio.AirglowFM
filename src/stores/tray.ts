import { defineStore } from "pinia";
import { ref, watchEffect } from "vue";
import { i18n } from "../i18n";
import { api, onTrayTogglePlay } from "../lib/api";
import { errorText } from "../lib/errors";
import { settingsFile } from "../lib/persist";
import { usePlayerStore } from "./player";

/** The tray icon's menu (kept in step with the player and the UI language) and the
 *  "Close to tray" setting. Its default comes from the backend: on for Windows and macOS, off on
 *  Linux, where GNOME may not show the tray at all. */
export const useTrayStore = defineStore("tray", () => {
  const closeToTray = ref(false);
  // Global composer: reactive to the language, usable outside components.
  const t = (key: string) => i18n.global.t(key);

  async function init() {
    const saved = await settingsFile.get<boolean>("closeToTray");
    closeToTray.value = typeof saved === "boolean" ? saved : await api.closeToTray();
    await api.setCloseToTray(closeToTray.value);

    const player = usePlayerStore();
    await onTrayTogglePlay(() => void player.togglePlay());
    watchEffect(() => {
      const status =
        player.state === "connecting"
          ? t("common.connecting")
          : player.state === "reconnecting"
            ? t("common.reconnecting")
            : player.state === "error"
              ? player.error
                ? errorText(player.error)
                : t("player.cantPlay")
              : player.state === "playing"
                ? (player.title ?? t("nowPlaying.live"))
                : t("nowPlaying.stopped");
      void api.setTrayInfo({
        station: player.station?.name.trim() || null,
        status: player.station ? status : null,
        playing: player.isActive,
        labels: {
          play: t("common.play"),
          stop: t("common.stop"),
          show: t("tray.show"),
          hide: t("tray.hide"),
          quit: t("tray.quit"),
        },
      });
    });
  }

  function setCloseToTray(on: boolean) {
    closeToTray.value = on;
    void api.setCloseToTray(on);
    void settingsFile.set("closeToTray", on);
  }

  return { closeToTray, init, setCloseToTray };
});
