import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { libraryFile } from "../lib/persist";
import { moveItem } from "../lib/reorder";
import type { Station } from "../lib/types";

const MAX_RECENTS = 30;

/** Favorites and recently played, saved locally. Full station records are stored so the
 *  lists work offline and don't need an API call on startup. */
export const useLibraryStore = defineStore("library", () => {
  const favorites = ref<Station[]>([]);
  const recents = ref<Station[]>([]);

  /** The list open on the player. Kept here so it survives a trip to another screen; not saved. */
  const playerList = ref<"favorites" | "recent">("favorites");

  const favoriteIds = computed(() => new Set(favorites.value.map((s) => s.stationuuid)));

  async function load() {
    favorites.value = (await libraryFile.get<Station[]>("favorites")) ?? [];
    recents.value = (await libraryFile.get<Station[]>("recents")) ?? [];
  }

  function isFavorite(id: string | undefined): boolean {
    return !!id && favoriteIds.value.has(id);
  }

  function toggleFavorite(station: Station) {
    favorites.value = isFavorite(station.stationuuid)
      ? favorites.value.filter((s) => s.stationuuid !== station.stationuuid)
      : [station, ...favorites.value];
    void libraryFile.set("favorites", favorites.value);
  }

  /** Puts a favorite at another place in the list. */
  function moveFavorite(id: string, to: number) {
    const from = favorites.value.findIndex((s) => s.stationuuid === id);
    if (from < 0 || from === to) return;
    favorites.value = moveItem(favorites.value, from, to);
    void libraryFile.set("favorites", favorites.value);
  }

  /** Adds the stations that aren't favorites yet below the current ones, in their own order.
   *  Returns how many were new. */
  function addFavorites(stations: Station[]): number {
    const known = new Set(favoriteIds.value);
    const added = stations.filter((s) => !known.has(s.stationuuid) && known.add(s.stationuuid));
    if (added.length) {
      favorites.value = [...favorites.value, ...added];
      void libraryFile.set("favorites", favorites.value);
    }
    return added.length;
  }

  function addRecent(station: Station) {
    recents.value = [station, ...recents.value.filter((s) => s.stationuuid !== station.stationuuid)].slice(
      0,
      MAX_RECENTS,
    );
    void libraryFile.set("recents", recents.value);
  }

  /** Deletes a station added by URL from both lists. */
  function remove(id: string) {
    favorites.value = favorites.value.filter((s) => s.stationuuid !== id);
    recents.value = recents.value.filter((s) => s.stationuuid !== id);
    void libraryFile.set("favorites", favorites.value);
    void libraryFile.set("recents", recents.value);
  }

  /** Swaps in a fresher copy of a saved station (from Station details, or edited by the user), keeping
   *  list order. */
  function refresh(station: Station) {
    const swap = (list: Station[]) =>
      list.some((s) => s.stationuuid === station.stationuuid)
        ? list.map((s) => (s.stationuuid === station.stationuuid ? station : s))
        : null;
    const favs = swap(favorites.value);
    if (favs) {
      favorites.value = favs;
      void libraryFile.set("favorites", favs);
    }
    const recs = swap(recents.value);
    if (recs) {
      recents.value = recs;
      void libraryFile.set("recents", recs);
    }
  }

  return {
    favorites,
    recents,
    playerList,
    load,
    isFavorite,
    toggleFavorite,
    moveFavorite,
    addFavorites,
    addRecent,
    remove,
    refresh,
  };
});
