import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { api, onPlayerEvent } from "../lib/api";
import { settingsFile } from "../lib/persist";
import { clampGain, DEFAULT_EQ, type EqGains, normalizeEq } from "../lib/eq";
import { listedCodec } from "../lib/station";
import type { EqSettings, PlayerState, Station } from "../lib/types";
import { useLibraryStore } from "./library";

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
  /** Volume normalization: play every station at a similar loudness. Off until the user turns it on. */
  const normalizeVolume = ref(false);
  const eq = ref<EqSettings>({ ...DEFAULT_EQ, gainsDb: [...DEFAULT_EQ.gainsDb] });

  /** False once the radio was stopped: a start still on its way to the backend is then called off. */
  let wanted = false;

  const isActive = computed(
    () => state.value === "playing" || state.value === "connecting" || state.value === "reconnecting",
  );

  async function init() {
    volume.value = (await settingsFile.get<number>("volume")) ?? 60;
    muted.value = (await settingsFile.get<boolean>("muted")) ?? false;
    normalizeVolume.value = (await settingsFile.get<boolean>("normalizeVolume")) ?? false;
    eq.value = normalizeEq(await settingsFile.get<EqSettings>("equalizer"));
    station.value = (await settingsFile.get<Station>("lastStation")) ?? null;
    await Promise.all([
      api.setVolume(volume.value / 100),
      api.setMuted(muted.value),
      api.setNormalizeVolume(normalizeVolume.value),
      api.setEqualizer(eq.value),
    ]);

    await onPlayerEvent((e) => {
      if (e.kind === "sleepTimer") return;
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
    wanted = true;
    station.value = s;
    state.value = "connecting";
    title.value = null;
    codec.value = listedCodec(s.codec);
    bitrateKbps.value = s.bitrate || null;
    error.value = null;
    useLibraryStore().addRecent(s);
    void settingsFile.set("lastStation", s);
    try {
      await api.playStation(s);
      if (!wanted) await api.stop();
    } catch (e) {
      state.value = "error";
      error.value = String(e);
    }
  }

  async function togglePlay() {
    if (!station.value) return;
    if (isActive.value) {
      await stop();
    } else {
      await play(station.value);
    }
  }

  async function stop() {
    wanted = false;
    state.value = "stopped";
    await api.stop();
  }

  /** The user edited the current station: shows the new name and, if it plays, switches to the new link. */
  async function update(s: Station) {
    if (station.value?.stationuuid !== s.stationuuid) return;
    const sameLink = station.value.url === s.url;
    station.value = s;
    void settingsFile.set("lastStation", s);
    if (sameLink) return;
    if (isActive.value) await play(s);
    else state.value = "stopped";
  }

  /** The user deleted this station: if it is the current one, stops it and goes back to none. */
  async function forget(id: string) {
    if (station.value?.stationuuid !== id) return;
    const wasActive = isActive.value;
    station.value = null;
    state.value = "stopped";
    title.value = null;
    codec.value = null;
    bitrateKbps.value = null;
    error.value = null;
    void settingsFile.set("lastStation", null);
    if (wasActive) await stop();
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

  function setNormalizeVolume(on: boolean) {
    normalizeVolume.value = on;
    void api.setNormalizeVolume(on);
    void settingsFile.set("normalizeVolume", on);
  }

  /** Applies at once (the engine ramps to it without clicks) and saves (debounced by the store). */
  function setEqualizer(settings: EqSettings) {
    eq.value = { enabled: settings.enabled, gainsDb: [...settings.gainsDb] as EqGains };
    void api.setEqualizer(eq.value);
    void settingsFile.set("equalizer", eq.value);
  }

  function setEqBand(band: number, db: number) {
    const gainsDb = [...eq.value.gainsDb] as EqGains;
    const value = clampGain(db);
    if (gainsDb[band] === value) return;
    gainsDb[band] = value;
    setEqualizer({ ...eq.value, gainsDb });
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
    normalizeVolume,
    eq,
    isActive,
    init,
    play,
    togglePlay,
    stop,
    update,
    forget,
    setVolume,
    setMuted,
    setNormalizeVolume,
    setEqualizer,
    setEqBand,
  };
});
