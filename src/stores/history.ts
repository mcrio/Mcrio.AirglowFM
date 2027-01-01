import { defineStore } from "pinia";
import { computed, ref, watch } from "vue";
import { addEntry, type HistoryEntry, normalizeHistory, songLine } from "../lib/history";
import { historyFile } from "../lib/persist";
import { usePlayerStore } from "./player";

/** How long a station may play without a song title before it is listed as sending none. */
const SILENT_AFTER_MS = 30_000;

/** Songs heard, newest first, saved only on this computer. Listens to the player store; a station
 *  that sends no titles gets one entry with `line: null`. */
export const useHistoryStore = defineStore("history", () => {
  const entries = ref<HistoryEntry[]>([]);

  /** One listen: from picking a station until it stops. Reconnects don't end it. */
  let listen: { stationId: string; line: string | null; silentId: string | null } | null = null;
  let silentTimer: ReturnType<typeof setTimeout> | undefined;
  const nowId = ref<string | null>(null);
  /** The entry being heard right now. */
  const currentId = computed(() => (usePlayerStore().state === "playing" ? nowId.value : null));

  async function init() {
    entries.value = normalizeHistory(await historyFile.get("songs"));
    const player = usePlayerStore();
    // Batched (not sync): a station switch changes station, state and title together, and the old
    // song must not be seen with the new station.
    watch(
      () => [player.station?.stationuuid, player.state, player.title] as const,
      ([stationId, state, rawTitle]) => {
        if (!stationId || state === "stopped" || state === "error" || listen?.stationId !== stationId) endListen();
        if (!stationId || state !== "playing") return;
        listen ??= { stationId, line: null, silentId: null };
        const line = songLine(rawTitle, player.station!.name);
        if (line) addSong(line);
        else if (!listen.line && !listen.silentId) silentTimer ??= setTimeout(addSilent, SILENT_AFTER_MS);
        else if (listen.line) nowId.value = null; // an ad or the station's name after a song
      },
    );
  }

  function endListen() {
    clearTimeout(silentTimer);
    silentTimer = undefined;
    listen = null;
    nowId.value = null;
  }

  function addSong(line: string) {
    clearTimeout(silentTimer);
    silentTimer = undefined;
    if (!listen) return;
    // Titles came after all: the "no song info" entry was wrong.
    if (listen.silentId) {
      const wrong = listen.silentId;
      entries.value = entries.value.filter((e) => e.id !== wrong);
      listen.silentId = null;
    }
    if (listen.line === line) {
      // The same song after a reconnect or an ad.
      const newest = entries.value[0];
      nowId.value = newest?.line === line && newest.station.stationuuid === listen.stationId ? newest.id : null;
      return;
    }
    listen.line = line;
    add(line);
  }

  function addSilent() {
    silentTimer = undefined;
    if (!listen) return;
    add(null);
    listen.silentId = nowId.value;
  }

  function add(line: string | null) {
    const s = usePlayerStore().station;
    if (!s) return;
    entries.value = addEntry(entries.value, {
      id: crypto.randomUUID(),
      at: Date.now(),
      station: { stationuuid: s.stationuuid, name: s.name.trim(), favicon: s.favicon },
      line,
    });
    nowId.value = entries.value[0].id;
    save();
  }

  function clear() {
    entries.value = [];
    nowId.value = null;
    save();
  }

  function save() {
    void historyFile.set("songs", entries.value);
  }

  return { entries, currentId, init, clear };
});
