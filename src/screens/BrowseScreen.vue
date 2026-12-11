<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import AppIcon from "../components/AppIcon.vue";
import NowPlayingBar from "../components/NowPlayingBar.vue";
import StationRow from "../components/StationRow.vue";
import { api } from "../lib/api";
import type { Category, Station } from "../lib/types";
import { type CategoryTab, type Pick, useBrowseStore } from "../stores/browse";
import { usePlayerStore } from "../stores/player";

/** Search by name plus browse by genre (tag), country and language. Picks in the three tabs combine,
 *  e.g. Jazz + France, and so do the Filters screen's options. */
defineOptions({ name: "BrowseScreen" });
const emit = defineEmits<{ navigate: ["player" | "filters"]; open: [Station] }>();
const player = usePlayerStore();
const browse = useBrowseStore();

const PAGE = 50;
const TABS: { value: CategoryTab; label: string }[] = [
  { value: "tags", label: "Genres" },
  { value: "countries", label: "Countries" },
  { value: "languages", label: "Languages" },
];
// Tags run into the thousands, most of them one-offs; countries are all worth listing.
const CATEGORY_LIMIT: Record<CategoryTab, number> = { tags: 60, countries: 250, languages: 80 };

const results = ref<Station[]>([]);
const loading = ref(false);
const error = ref<string | null>(null);
const hasMore = ref(false);
const appending = ref(false);
let requestId = 0;

const categories = ref<Record<CategoryTab, Pick[] | null>>({ tags: null, countries: null, languages: null });
const categoryError = ref<string | null>(null);
const listEl = ref<HTMLElement | null>(null);

function capitalize(s: string): string {
  return s.charAt(0).toUpperCase() + s.slice(1);
}

function toPick(kind: CategoryTab, c: Category): Pick | null {
  if (kind === "countries") return c.code ? { value: c.code, label: c.name } : null;
  return { value: c.name, label: capitalize(c.name) };
}

async function loadCategories(kind: CategoryTab) {
  if (categories.value[kind]) return;
  categoryError.value = null;
  try {
    const list = await api.listCategories(kind, CATEGORY_LIMIT[kind]);
    categories.value[kind] = list.map((c) => toPick(kind, c)).filter((p): p is Pick => p !== null);
  } catch (e) {
    categoryError.value = String(e);
  }
}

/** Chips for the open tab. A pick that isn't in the top list (say, a tag from Station details) goes first. */
const chips = computed<Pick[]>(() => {
  const list = categories.value[browse.tab] ?? [];
  const picked = browse.picks[browse.tab];
  if (picked && !list.some((p) => p.value === picked.value))
    return [{ ...picked, label: capitalize(picked.label) }, ...list];
  return list;
});

const pickLabels = computed(() =>
  TABS.map((t) => browse.picks[t.value])
    .filter((p): p is Pick => p !== null)
    .map((p) => capitalize(p.label)),
);

const heading = computed(() => {
  const within = pickLabels.value.join(" · ");
  if (browse.query.trim()) return within ? `Results in ${within}` : "Results";
  return within ? `${within} stations` : "All stations";
});

async function search(append = false) {
  const id = ++requestId;
  loading.value = true;
  appending.value = append;
  error.value = null;
  try {
    const offset = append ? results.value.length : 0;
    const page = await api.searchStations({ ...browse.searchQuery, limit: PAGE, offset });
    if (id !== requestId) return;
    if (append) {
      const seen = new Set(results.value.map((s) => s.stationuuid));
      results.value = [...results.value, ...page.filter((s) => !seen.has(s.stationuuid))];
    } else {
      results.value = page;
      listEl.value?.scrollTo({ top: 0 });
    }
    // HLS stations are dropped after the API's limit, so a full page can come back a little short.
    hasMore.value = page.length >= PAGE / 2;
  } catch (e) {
    if (id === requestId) error.value = String(e);
  } finally {
    if (id === requestId) loading.value = false;
  }
}

let timer: ReturnType<typeof setTimeout> | undefined;
watch(
  () => browse.searchQuery,
  () => {
    clearTimeout(timer);
    timer = setTimeout(() => void search(), 300);
  },
  { deep: true },
);
watch(
  () => browse.tab,
  (t) => void loadCategories(t),
);

function searchNow() {
  clearTimeout(timer);
  void search();
}

/** A mouse wheel scrolls the chip row sideways. */
function onChipWheel(e: WheelEvent) {
  const el = e.currentTarget as HTMLElement;
  if (Math.abs(e.deltaY) <= Math.abs(e.deltaX)) return;
  e.preventDefault();
  el.scrollLeft += e.deltaY;
}

// Stay on Browse so the user can sample several stations in a row.
function play(s: Station) {
  void player.play(s);
}

onMounted(() => {
  void search();
  void loadCategories(browse.tab);
});
</script>

<template>
  <main class="flex h-full flex-col gap-3.5 p-5">
    <header class="flex h-11 shrink-0 items-center gap-2">
      <button class="icon-button" aria-label="Back to player" @click="emit('navigate', 'player')">
        <AppIcon name="back" />
      </button>
      <h1 class="m-0 grow text-center text-[17px] font-bold">Browse</h1>
      <button
        class="icon-button relative"
        :aria-label="browse.filtersActive ? 'Filters (some are on)' : 'Filters: sort, codec, bitrate, broken stations'"
        @click="emit('navigate', 'filters')"
      >
        <AppIcon name="filter" />
        <span v-if="browse.filtersActive" class="absolute top-2 right-2 size-2 rounded-full bg-accent" />
      </button>
    </header>

    <label
      class="flex h-11 shrink-0 items-center gap-2.5 rounded-full border px-4 text-muted focus-within:border-accent"
      :style="{ background: 'var(--ag-surface)', borderColor: 'var(--ag-surface-border)' }"
    >
      <AppIcon name="search" :size="16" />
      <span class="sr-only">Search stations</span>
      <input
        v-model="browse.query"
        type="search"
        class="min-w-0 grow bg-transparent text-sm text-fg outline-none placeholder:text-muted"
        placeholder="Search stations by name"
        @keydown.enter="searchNow"
      />
    </label>

    <div class="flex h-9 shrink-0 gap-1 rounded-full bg-surface p-1" role="tablist" aria-label="Browse by">
      <button
        v-for="t in TABS"
        :key="t.value"
        role="tab"
        class="relative flex-1 rounded-full text-[13px] transition-colors"
        :class="browse.tab === t.value ? 'bg-fg font-semibold text-bg' : 'text-muted'"
        :aria-selected="browse.tab === t.value"
        @click="browse.tab = t.value"
      >
        {{ t.label }}
        <span
          v-if="browse.picks[t.value] && browse.tab !== t.value"
          class="absolute top-1.5 ml-1 inline-block size-1.5 rounded-full bg-accent"
          aria-hidden="true"
        />
        <span v-if="browse.picks[t.value]" class="sr-only">(1 picked)</span>
      </button>
    </div>

    <div
      class="no-scrollbar -mx-5 flex h-[34px] shrink-0 gap-1.5 overflow-x-auto px-5"
      role="group"
      :aria-label="TABS.find((t) => t.value === browse.tab)?.label"
      @wheel="onChipWheel"
    >
      <p v-if="categoryError" class="m-0 flex items-center gap-2 text-[13px] text-favorite">
        Can't load the list.
        <button class="underline" @click="loadCategories(browse.tab)">Retry</button>
      </p>
      <p v-else-if="!categories[browse.tab] && chips.length === 0" class="m-0 flex items-center text-[13px] text-muted">
        Loading…
      </p>
      <button
        v-for="c in chips"
        :key="c.value"
        class="chip px-2.5!"
        :class="{ 'chip-on': browse.picks[browse.tab]?.value === c.value }"
        :aria-pressed="browse.picks[browse.tab]?.value === c.value"
        @click="browse.togglePick(browse.tab, c)"
      >
        {{ c.label }}
      </button>
    </div>

    <div class="flex h-6 shrink-0 items-center justify-between gap-2 px-1">
      <h2 class="m-0 flex min-w-0 items-center gap-1 text-[15px] font-bold">
        <span class="truncate">{{ heading }}</span>
        <button
          v-if="pickLabels.length"
          class="-my-2.5 flex size-11 shrink-0 items-center justify-center text-muted"
          aria-label="Clear genre, country and language"
          @click="browse.clearPicks()"
        >
          <AppIcon name="close" :size="14" />
        </button>
      </h2>
      <button class="flex h-6 shrink-0 items-center gap-1 text-[13px] text-muted" @click="emit('navigate', 'filters')">
        Sort: {{ browse.sortLabel }}
        <AppIcon name="chevronDown" :size="14" />
      </button>
    </div>

    <div class="relative -mt-2 flex min-h-0 grow flex-col">
      <!-- Shown on every search, including when older results stay on screen meanwhile. -->
      <div v-if="loading" class="loading-bar absolute inset-x-1 top-0 z-10" role="progressbar" aria-label="Searching" />
      <div
        ref="listEl"
        class="flex min-h-0 grow flex-col overflow-y-auto transition-opacity"
        :class="loading && !appending ? 'opacity-50' : ''"
        :aria-busy="loading"
      >
        <p v-if="error" class="px-1 text-[13px] text-favorite">{{ error }}</p>
        <p v-else-if="loading && results.length === 0" class="px-1 text-[13px] text-muted">Loading…</p>
        <p v-else-if="!loading && results.length === 0" class="px-1 text-[13px] text-muted">No stations found.</p>
        <StationRow
          v-for="s in results"
          :key="s.stationuuid"
          :station="s"
          :playing="player.station?.stationuuid === s.stationuuid && player.isActive"
          with-favorite
          @play="play"
          @open="emit('open', $event)"
        />
        <button
          v-if="hasMore && results.length > 0 && !error"
          class="pill-button mx-auto my-3 shrink-0"
          :disabled="loading"
          @click="search(true)"
        >
          {{ loading ? "Loading…" : "Show more" }}
        </button>
      </div>
    </div>

    <NowPlayingBar @open="emit('navigate', 'player')" />
  </main>
</template>
