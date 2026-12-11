import { defineStore } from "pinia";
import { watchEffect } from "vue";
import { i18n } from "../i18n";
import { api, onMediaCommand } from "../lib/api";
import { errorText } from "../lib/errors";
import { usePlayerStore } from "./player";

/** The system media controls and media keys (MPRIS on Linux, the media flyout on Windows, Now
 *  Playing on macOS): kept in step with the player and the UI language. A live stream can't pause,
 *  so Pause stops it, like the player's own button. */
export const useMediaControlsStore = defineStore("mediaControls", () => {
  // Global composer: reactive to the language, usable outside components.
  const t = (key: string) => i18n.global.t(key);

  async function init() {
    const player = usePlayerStore();
    await onMediaCommand((command) => {
      const wantsPlaying = command === "toggle" ? !player.isActive : command === "play";
      if (wantsPlaying !== player.isActive) void player.togglePlay();
    });
    watchEffect(() => {
      const station = player.station;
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
                ? t("nowPlaying.live")
                : t("nowPlaying.stopped");
      void api.setMediaInfo({
        station: station?.name.trim() || null,
        // A title left over from before a stop isn't what's playing.
        song: player.state === "playing" ? player.title?.trim() || null : null,
        status: station ? status : null,
        artUrl: station?.favicon || null,
        playback: !station ? "stopped" : player.isActive ? "playing" : "paused",
      });
    });
  }

  return { init };
});
