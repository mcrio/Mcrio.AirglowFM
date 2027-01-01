import { defineStore } from "pinia";
import { ref, watch } from "vue";
import { api, onPlayerEvent } from "../lib/api";
import { usePlayerStore } from "./player";

/** The sleep timer: fades the radio out and stops it after a while. Used once and never saved. The
 *  backend counts the time, because webviews slow down the timers of hidden windows. */
export const useSleepStore = defineStore("sleep", () => {
  /** Null while the timer is off. */
  const minutesLeft = ref<number | null>(null);
  /** The time picked for the running timer, in minutes. */
  const picked = ref<number | null>(null);

  /** The last half minute, while the music fades out. */
  const fading = ref(false);

  async function init() {
    const player = usePlayerStore();
    await onPlayerEvent((e) => {
      if (e.kind !== "sleepTimer") return;
      if (e.minutesLeft > 0) {
        // Late news from a timer that was just turned off doesn't count.
        if (minutesLeft.value !== null) {
          minutesLeft.value = e.minutesLeft;
          fading.value = e.fading;
        }
        return;
      }
      // The backend has stopped the station. Stopping the player as well keeps the weekly schedule
      // and the startup retries, which go on only after an error, from starting it again.
      void player.stop();
    });
    // However the radio was stopped, the timer is over (the backend drops its own on a stop). After
    // an error it goes on, since the station may be tried again.
    watch(
      () => player.state,
      (state) => {
        if (state === "stopped") show(null);
      },
    );
  }

  function show(minutes: number | null) {
    minutesLeft.value = picked.value = minutes;
    fading.value = false;
  }

  /** Null turns it off. */
  function set(minutes: number | null) {
    show(minutes);
    void api.setSleepTimer(minutes);
  }

  return { minutesLeft, picked, fading, init, set };
});
