<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../components/AppIcon.vue";
import NowPlayingBar from "../components/NowPlayingBar.vue";
import StationRow from "../components/StationRow.vue";
import { api } from "../lib/api";
import { errorText } from "../lib/errors";
import { countryName, languageName } from "../lib/names";
import type { Category, Station } from "../lib/types";
import { type CategoryTab, type Pick, useBrowseStore } from "../stores/browse";
import { usePlayerStore } from "../stores/player";

/** Search by name plus browse by genre (tag), country and language. Picks in the three tabs combine,
 *  e.g. Jazz + France, and so do the Filters screen's options. */
defineOptions({ name: "BrowseScreen" });
const emit = defineEmits<{ navigate: ["player" | "filters"]; open: [Station] }>();
const player = usePlayerStore();
const browse = useBrowseStore();
const { t } = useI18n();

const PAGE = 50;
const TABS = computed<{ value: CategoryTab; label: string }[]>(() => [
  { value: "tags", label: t("browse.genres") },
  { value: "countries", label: t("browse.countries") },
  { value: "languages", label: t("browse.languages") },
]);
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
  if (kind === "countries") return c.code ? { value: c.code, label: c.name, code: c.code } : null;
  if (kind === "languages") return { value: c.name, label: c.name, code: c.iso_639 ?? undefined };
  return { value: c.name, label: c.name };
}

/** Countries and languages in the UI language (from their ISO codes); genres as tagged. */
function pickLabel(kind: CategoryTab, p: Pick): string {
  if (kind === "countries") return countryName(p.code, p.label);
  if (kind === "languages") return languageName(p.code, p.label);
  return capitalize(p.label);
}

async function loadCategories(kind: CategoryTab) {
  if (categories.value[kind]) return;
  categoryError.value = null;
  try {
    const list = await api.listCategories(kind, CATEGORY_LIMIT[kind]);
    categories.value[kind] = list.map((c) => toPick(kind, c)).filter((p): p is Pick => p !== null);
  } catch (e) {
    categoryError.value = errorText(e);
  }
}

/** Chips for the open tab. A pick that isn't in the top list (say, a tag from Station details) goes first. */
const chips = computed<(Pick & { text: string })[]>(() => {
  const kind = browse.tab;
  const list = categories.value[kind] ?? [];
  const picked = browse.picks[kind];
  const all = picked && !list.some((p) => p.value === picked.value) ? [picked, ...list] : list;
  return all.map((p) => ({ ...p, text: pickLabel(kind, p) }));
});

const pickLabels = computed(() =>
  TABS.value.flatMap((tab) => {
    const p = browse.picks[tab.value];
    return p ? [pickLabel(tab.value, p)] : [];
  }),
);

const heading = computed(() => {
  const within = pickLabels.value.join(" · ");
  if (browse.query.trim()) return within ? t("browse.resultsIn", { within }) : t("browse.results");
  return within ? t("browse.stationsIn", { within }) : t("browse.allStations");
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
    if (id === requestId) error.value = errorText(e);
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
      <button class="icon-button" :aria-label="t('common.backToPlayer')" @click="emit('navigate', 'player')">
        <AppIcon name="back" />
      </button>
      <h1 class="m-0 grow text-center text-[17px] font-bold">{{ t("browse.title") }}</h1>
      <button
        class="icon-button relative"
        :aria-label="browse.filtersActive ? t('browse.filtersActive') : t('browse.filters')"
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
      <span class="sr-only">{{ t("browse.searchLabel") }}</span>
      <input
        v-model="browse.query"
        type="search"
        class="min-w-0 grow bg-transparent text-sm text-fg outline-none placeholder:text-muted"
        :placeholder="t('browse.searchPlaceholder')"
        @keydown.enter="searchNow"
      />
    </label>

    <div class="flex h-9 shrink-0 gap-1 rounded-full bg-surface p-1" role="tablist" :aria-label="t('browse.browseBy')">
      <button
        v-for="tab in TABS"
        :key="tab.value"
        role="tab"
        class="relative min-w-0 flex-1 truncate rounded-full px-1 text-[13px] transition-colors"
        :class="browse.tab === tab.value ? 'bg-fg font-semibold text-bg' : 'text-muted'"
        :aria-selected="browse.tab === tab.value"
        @click="browse.tab = tab.value"
      >
        {{ tab.label }}
        <span
          v-if="browse.picks[tab.value] && browse.tab !== tab.value"
          class="absolute top-1.5 ml-1 inline-block size-1.5 rounded-full bg-accent"
          aria-hidden="true"
        />
        <span v-if="browse.picks[tab.value]" class="sr-only">{{ t("browse.onePicked") }}</span>
      </button>
    </div>

    <div
      class="no-scrollbar -mx-5 flex h-[34px] shrink-0 gap-1.5 overflow-x-auto px-5"
      role="group"
      :aria-label="TABS.find((tab) => tab.value === browse.tab)?.label"
      @wheel="onChipWheel"
    >
      <p v-if="categoryError" class="m-0 flex items-center gap-2 text-[13px] text-favorite">
        {{ t("browse.cantLoadList") }}
        <button class="underline" @click="loadCategories(browse.tab)">{{ t("common.retry") }}</button>
      </p>
      <p v-else-if="!categories[browse.tab] && chips.length === 0" class="m-0 flex items-center text-[13px] text-muted">
        {{ t("common.loading") }}
      </p>
      <button
        v-for="c in chips"
        :key="c.value"
        class="chip px-2.5!"
        :class="{ 'chip-on': browse.picks[browse.tab]?.value === c.value }"
        :aria-pressed="browse.picks[browse.tab]?.value === c.value"
        @click="browse.togglePick(browse.tab, c)"
      >
        {{ c.text }}
      </button>
    </div>

    <div class="flex h-6 shrink-0 items-center justify-between gap-2 px-1">
      <h2 class="m-0 flex min-w-0 items-center gap-1 text-[15px] font-bold">
        <span class="truncate">{{ heading }}</span>
        <button
          v-if="pickLabels.length"
          class="-my-2.5 flex size-11 shrink-0 items-center justify-center text-muted"
          :aria-label="t('browse.clearPicks')"
          @click="browse.clearPicks()"
        >
          <AppIcon name="close" :size="14" />
        </button>
      </h2>
      <button class="flex h-6 shrink-0 items-center gap-1 text-[13px] text-muted" @click="emit('navigate', 'filters')">
        {{ t("browse.sort", { order: t(`filters.order.${browse.filters.order}`) }) }}
        <AppIcon name="chevronDown" :size="14" />
      </button>
    </div>

    <div class="relative -mt-2 flex min-h-0 grow flex-col">
      <!-- Shown on every search, including when older results stay on screen meanwhile. -->
      <div v-if="loading" class="loading-bar absolute inset-x-1 top-0 z-10" role="progressbar" :aria-label="t('browse.searching')" />
      <div
        ref="listEl"
        class="flex min-h-0 grow flex-col overflow-y-auto transition-opacity"
        :class="loading && !appending ? 'opacity-50' : ''"
        :aria-busy="loading"
      >
        <p v-if="error" class="px-1 text-[13px] text-favorite">{{ error }}</p>
        <p v-else-if="loading && results.length === 0" class="px-1 text-[13px] text-muted">
          {{ t("common.loading") }}
        </p>
        <p v-else-if="!loading && results.length === 0" class="px-1 text-[13px] text-muted">
          {{ t("browse.noStations") }}
        </p>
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
          {{ loading ? t("common.loading") : t("browse.showMore") }}
        </button>
      </div>
    </div>

    <NowPlayingBar @open="emit('navigate', 'player')" />
  </main>
</template>
