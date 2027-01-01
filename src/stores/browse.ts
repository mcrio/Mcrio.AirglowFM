import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { settingsFile } from "../lib/persist";
import type { SearchQuery, SortOrder } from "../lib/types";

export type CategoryTab = "tags" | "countries" | "languages";

/** Sort orders offered for the list; "random" is only for "Surprise me". */
export type ListOrder = Exclude<SortOrder, "random">;

/** Filters screen options, saved in settings.json. */
export interface Filters {
  order: ListOrder;
  /** API codec name ("MP3", "AAC", ...), or null for any. */
  codec: string | null;
  /** kbps, 0 for any. */
  bitrateMin: number;
  hideBroken: boolean;
}

export const DEFAULT_FILTERS: Filters = { order: "popular", codec: null, bitrateMin: 0, hideBroken: true };

/** Labels are `filters.order.<value>`. */
export const SORT_OPTIONS: ListOrder[] = ["popular", "trending", "topVoted", "name"];
export const CODEC_OPTIONS = ["MP3", "AAC", "OGG", "FLAC"];
export const BITRATE_OPTIONS = [64, 128, 192, 320];

/** A picked genre, country or language. `value` is what the API filters on; `label` is the API's
 *  (English) name, and `code` the ISO code a country or language is shown in the UI language by. */
export interface Pick {
  value: string;
  label: string;
  code?: string;
}

/** A pick as listed in Browse: `text` is its name in the UI language, `count` its station count
 *  (0 when unknown, e.g. a recent pick the current list doesn't have). */
export interface CategoryEntry extends Pick {
  text: string;
  count: number;
}

/** How many recently used picks each tab remembers. */
const MAX_RECENT_PICKS = 6;

function normalizeRecentPicks(saved: unknown): Record<CategoryTab, Pick[]> {
  const out: Record<CategoryTab, Pick[]> = { tags: [], countries: [], languages: [] };
  if (!saved || typeof saved !== "object") return out;
  for (const kind of Object.keys(out) as CategoryTab[]) {
    const list = (saved as Record<string, unknown>)[kind];
    if (!Array.isArray(list)) continue;
    out[kind] = list
      .filter((p): p is Pick => !!p && typeof p.value === "string" && typeof p.label === "string")
      .map((p) => ({ value: p.value, label: p.label, ...(typeof p.code === "string" ? { code: p.code } : {}) }))
      .slice(0, MAX_RECENT_PICKS);
  }
  return out;
}

function normalizeFilters(saved: Partial<Filters> | null | undefined): Filters {
  const f = { ...DEFAULT_FILTERS, ...(saved ?? {}) };
  return {
    order: SORT_OPTIONS.includes(f.order) ? f.order : DEFAULT_FILTERS.order,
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
  /** Most recent first; saved in settings.json so they survive restarts. */
  /** Set by the player's Search button: Browse focuses its search box when it next opens. */
  const focusSearch = ref(false);
  const recentPicks = ref<Record<CategoryTab, Pick[]>>({ tags: [], countries: [], languages: [] });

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
    const [saved, recent] = await Promise.all([
      settingsFile.get<Partial<Filters>>("filters"),
      settingsFile.get<unknown>("recentPicks"),
    ]);
    filters.value = normalizeFilters(saved);
    recentPicks.value = normalizeRecentPicks(recent);
  }

  function rememberPick(kind: CategoryTab, pick: Pick) {
    const { value, label, code } = pick;
    const entry: Pick = code ? { value, label, code } : { value, label };
    const list = [entry, ...recentPicks.value[kind].filter((p) => p.value !== value)].slice(0, MAX_RECENT_PICKS);
    recentPicks.value = { ...recentPicks.value, [kind]: list };
    void settingsFile.set("recentPicks", recentPicks.value);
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
    const on = picks.value[kind]?.value !== pick.value;
    picks.value = { ...picks.value, [kind]: on ? pick : null };
    if (on) rememberPick(kind, pick);
  }

  function clearPicks() {
    picks.value = { tags: null, countries: null, languages: null };
  }

  /** From Station details: show this genre, and nothing else, in Browse. */
  function showGenre(tag: string) {
    query.value = "";
    clearPicks();
    picks.value.tags = { value: tag, label: tag };
    rememberPick("tags", picks.value.tags);
    tab.value = "tags";
  }

  return {
    filters,
    query,
    tab,
    picks,
    recentPicks,
    focusSearch,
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
