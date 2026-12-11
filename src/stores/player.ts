import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { api, onPlayerEvent } from "../lib/api";
import { settingsFile } from "../lib/persist";
import type { EqSettings, PlayerState, Station } from "../lib/types";
import { useLibraryStore } from "./library";

const DEFAULT_EQ: EqSettings = { enabled: true, gainsDb: [0, 0, 0, 0, 0] };

export const usePlayerStore = defineStore("player", () => {
  const station = ref<Station | null>(null);
  const state = ref<PlayerState>("stopped");
  const title = ref<string | null>(null);
  const codec = ref<string | null>(null);
  const bitrateKbps = ref<number | null>(null);
  const error = ref<string | null>(null);
  /** Slider position, 0..100. */
  const volume = ref(60);
  const muted = ref(false);
  const eq = ref<EqSettings>({ ...DEFAULT_EQ, gainsDb: [...DEFAULT_EQ.gainsDb] });

  const isActive = computed(() => state.value === "playing" || state.value === "connecting");

  async function init() {
    volume.value = (await settingsFile.get<number>("volume")) ?? 60;
    muted.value = (await settingsFile.get<boolean>("muted")) ?? false;
    eq.value = (await settingsFile.get<EqSettings>("equalizer")) ?? eq.value;
    station.value = (await settingsFile.get<Station>("lastStation")) ?? null;
    await Promise.all([api.setVolume(volume.value / 100), api.setMuted(muted.value), api.setEqualizer(eq.value)]);

    await onPlayerEvent((e) => {
      // Ignore late events from a station we've already switched away from.
      if (!station.value || e.stationId !== station.value.stationuuid) return;
      if (e.kind === "title") {
        title.value = e.title;
        return;
      }
      state.value = e.state;
      if (e.state === "playing") {
        codec.value = e.codec;
        bitrateKbps.value = e.bitrateKbps ?? (station.value.bitrate || null);
        error.value = null;
      } else if (e.state === "error") {
        error.value = e.message;
      }
    });
  }

  async function play(s: Station) {
    station.value = s;
    state.value = "connecting";
    title.value = null;
    codec.value = s.codec || null;
    bitrateKbps.value = s.bitrate || null;
    error.value = null;
    useLibraryStore().addRecent(s);
    void settingsFile.set("lastStation", s);
    try {
      await api.playStation(s);
    } catch (e) {
      state.value = "error";
      error.value = String(e);
    }
  }

  async function togglePlay() {
    if (!station.value) return;
    if (isActive.value) {
      state.value = "stopped";
      await api.stop();
    } else {
      await play(station.value);
    }
  }

  function setVolume(v: number) {
    volume.value = Math.max(0, Math.min(100, Math.round(v)));
    if (volume.value > 0 && muted.value) setMuted(false);
    void api.setVolume(volume.value / 100);
    void settingsFile.set("volume", volume.value);
  }

  function setMuted(m: boolean) {
    muted.value = m;
    void api.setMuted(m);
    void settingsFile.set("muted", m);
  }

  function setEqualizer(settings: EqSettings) {
    eq.value = settings;
    void api.setEqualizer(settings);
    void settingsFile.set("equalizer", settings);
  }

  return {
    station,
    state,
    title,
    codec,
    bitrateKbps,
    error,
    volume,
    muted,
    eq,
    isActive,
    init,
    play,
    togglePlay,
    setVolume,
    setMuted,
    setEqualizer,
  };
});
