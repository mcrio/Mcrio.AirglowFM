import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { settingsFile } from "../lib/persist";
import type { SearchQuery, SortOrder } from "../lib/types";

export type CategoryTab = "tags" | "countries" | "languages";

/** Filters screen options, saved in settings.json. */
export interface Filters {
  order: SortOrder;
  /** API codec name ("MP3", "AAC", ...), or null for any. */
  codec: string | null;
  /** kbps, 0 for any. */
  bitrateMin: number;
  hideBroken: boolean;
}

export const DEFAULT_FILTERS: Filters = { order: "popular", codec: null, bitrateMin: 0, hideBroken: true };

export const SORT_OPTIONS: { value: SortOrder; label: string }[] = [
  { value: "popular", label: "Popular" },
  { value: "trending", label: "Trending" },
  { value: "topVoted", label: "Top voted" },
  { value: "name", label: "Name" },
  { value: "random", label: "Random" },
];
export const CODEC_OPTIONS = ["MP3", "AAC", "OGG", "FLAC"];
export const BITRATE_OPTIONS = [64, 128, 192, 320];

/** A picked genre, country or language. `value` is what the API filters on. */
export interface Pick {
  value: string;
  label: string;
}

function normalizeFilters(saved: Partial<Filters> | null | undefined): Filters {
  const f = { ...DEFAULT_FILTERS, ...(saved ?? {}) };
  return {
    order: SORT_OPTIONS.some((o) => o.value === f.order) ? f.order : DEFAULT_FILTERS.order,
    codec: f.codec && CODEC_OPTIONS.includes(f.codec) ? f.codec : null,
    bitrateMin: BITRATE_OPTIONS.includes(f.bitrateMin) ? f.bitrateMin : 0,
    hideBroken: typeof f.hideBroken === "boolean" ? f.hideBroken : true,
  };
}

/** What the Browse screen shows: the name search, the genre/country/language picks and the filters.
 *  Lives in a store so Station details can jump to a genre and the Filters screen can change it. */
export const useBrowseStore = defineStore("browse", () => {
  const filters = ref<Filters>({ ...DEFAULT_FILTERS });
  const query = ref("");
  const tab = ref<CategoryTab>("tags");
  const picks = ref<Record<CategoryTab, Pick | null>>({ tags: null, countries: null, languages: null });

  const sortLabel = computed(() => SORT_OPTIONS.find((o) => o.value === filters.value.order)?.label ?? "Popular");
  const filtersActive = computed(
    () =>
      filters.value.codec !== null ||
      filters.value.bitrateMin !== 0 ||
      filters.value.hideBroken !== DEFAULT_FILTERS.hideBroken,
  );

  const searchQuery = computed<SearchQuery>(() => ({
    name: query.value.trim() || undefined,
    tag: picks.value.tags?.value,
    countrycode: picks.value.countries?.value,
    language: picks.value.languages?.value,
    order: filters.value.order,
    codec: filters.value.codec ?? undefined,
    bitrateMin: filters.value.bitrateMin || undefined,
    hideBroken: filters.value.hideBroken,
  }));

  async function load() {
    filters.value = normalizeFilters(await settingsFile.get<Partial<Filters>>("filters"));
  }

  function setFilters(patch: Partial<Filters>) {
    filters.value = { ...filters.value, ...patch };
    void settingsFile.set("filters", filters.value);
  }

  function resetFilters() {
    setFilters({ ...DEFAULT_FILTERS });
  }

  /** Picks a chip, or unpicks it when it's already picked. */
  function togglePick(kind: CategoryTab, pick: Pick) {
    picks.value = { ...picks.value, [kind]: picks.value[kind]?.value === pick.value ? null : pick };
  }

  function clearPicks() {
    picks.value = { tags: null, countries: null, languages: null };
  }

  /** From Station details: show this genre, and nothing else, in Browse. */
  function showGenre(tag: string) {
    query.value = "";
    clearPicks();
    picks.value.tags = { value: tag, label: tag };
    tab.value = "tags";
  }

  return {
    filters,
    query,
    tab,
    picks,
    sortLabel,
    filtersActive,
    searchQuery,
    load,
    setFilters,
    resetFilters,
    togglePick,
    clearPicks,
    showGenre,
  };
});
