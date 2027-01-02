<script setup lang="ts">
import { computed, nextTick, onActivated, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../components/AppIcon.vue";
import CategoryPicker from "../components/CategoryPicker.vue";
import NowPlayingBar from "../components/NowPlayingBar.vue";
import StationRow from "../components/StationRow.vue";
import { api } from "../lib/api";
import { hasVideo } from "../lib/codec";
import { looksLikeLink } from "../lib/customStation";
import { useDragScroll } from "../lib/dragScroll";
import { errorText } from "../lib/errors";
import { countryName, languageName } from "../lib/names";
import { pickSurprise } from "../lib/surprise";
import { type SystemPlace, systemPlace } from "../lib/systemLocale";
import type { Category, Station } from "../lib/types";
import { type CategoryEntry, type CategoryTab, type Pick, useBrowseStore } from "../stores/browse";
import { useLibraryStore } from "../stores/library";
import { usePlayerStore } from "../stores/player";

/** Search by name plus browse by genre (tag), country and language. Picks in the three tabs combine,
 *  e.g. Jazz + France, and so do the Filters screen's options. */
defineOptions({ name: "BrowseScreen" });
const emit = defineEmits<{ navigate: ["player" | "filters"]; open: [Station]; add: [link?: string] }>();
const library = useLibraryStore();
const player = usePlayerStore();
const browse = useBrowseStore();
const { t } = useI18n();

const PAGE = 50;
const MAX_EMPTY_PAGES = 5;
const TABS = computed<{ value: CategoryTab; label: string }[]>(() => [
  { value: "tags", label: t("browse.genres") },
  { value: "countries", label: t("browse.countries") },
  { value: "languages", label: t("browse.languages") },
]);
// The full lists behind "All …". Tags run into the thousands, most of them one-offs, so only the
// 500 biggest (the API's cap here); every country and every real language fits.
const CATEGORY_LIMIT: Record<CategoryTab, number> = { tags: 500, countries: 300, languages: 500 };
/** Popular chips in the row, after the user's own country or language and recent picks. */
const ROW_POPULAR = 8;
const ALL_LABEL = { tags: "browse.allGenres", countries: "browse.allCountries", languages: "browse.allLanguages" } as const;

const results = ref<Station[]>([]);
const loading = ref(false);
const error = ref<string | null>(null);
const hasMore = ref(false);
const appending = ref(false);
let requestId = 0;
/** Where the directory's next page starts: past the TV channels too, which aren't shown. */
let nextOffset = 0;

/** Each tab's list, most stations first. */
const categories = ref<Record<CategoryTab, (Pick & { count: number })[] | null>>({
  tags: null,
  countries: null,
  languages: null,
});
const categoryError = ref<string | null>(null);
const listEl = ref<HTMLElement | null>(null);

function capitalize(s: string): string {
  return s.charAt(0).toUpperCase() + s.slice(1);
}

function toPick(kind: CategoryTab, c: Category): (Pick & { count: number }) | null {
  const count = c.stationcount;
  if (kind === "countries") return c.code ? { value: c.code, label: c.name, code: c.code, count } : null;
  // "english,spanish" and the like are stations' language lists that leaked into the index.
  if (kind === "languages")
    return /[,;/]/.test(c.name) ? null : { value: c.name, label: c.name, code: c.iso_639 ?? undefined, count };
  return { value: c.name, label: c.name, count };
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
    categories.value[kind] = list
      .map((c) => toPick(kind, c))
      .filter((p): p is Pick & { count: number } => p !== null);
  } catch (e) {
    categoryError.value = errorText(e);
  }
}

/** Every entry of a tab, named in the UI language. */
const entries = computed<Record<CategoryTab, CategoryEntry[]>>(() => {
  const out = { tags: [], countries: [], languages: [] } as Record<CategoryTab, CategoryEntry[]>;
  for (const kind of Object.keys(out) as CategoryTab[])
    out[kind] = (categories.value[kind] ?? []).map((p) => ({ ...p, text: pickLabel(kind, p) }));
  return out;
});

function entryFor(kind: CategoryTab, p: Pick): CategoryEntry {
  return entries.value[kind].find((e) => e.value === p.value) ?? { ...p, text: pickLabel(kind, p), count: 0 };
}

/** The user's own country and language (from the system locale), pinned first. */
const place = ref<SystemPlace>({ region: null, language: null });
const pinned = computed<Record<CategoryTab, CategoryEntry | null>>(() => {
  const { region, language } = place.value;
  let english = "";
  try {
    english = (language && new Intl.DisplayNames(["en"], { type: "language" }).of(language)?.toLowerCase()) || "";
  } catch {
    // not a language code Intl knows
  }
  return {
    tags: null,
    countries: (region && entries.value.countries.find((e) => e.code?.toUpperCase() === region)) || null,
    languages:
      (language &&
        entries.value.languages.find((e) => e.code?.toLowerCase() === language || e.label.toLowerCase() === english)) ||
      null,
  };
});

/** Recent picks in the order the row shows them. Taken when the tab opens rather than on every click,
 *  so a chip doesn't jump to the front under the pointer. */
const rowRecents = ref<Record<CategoryTab, Pick[]>>({ tags: [], countries: [], languages: [] });
function refreshRowRecents() {
  rowRecents.value = { ...browse.recentPicks };
}

function dedupe(list: CategoryEntry[]): CategoryEntry[] {
  const seen = new Set<string>();
  return list.filter((e) => !seen.has(e.value) && !!seen.add(e.value));
}

/** Chips for the open tab: own country or language, recent picks, then the most popular. A pick from
 *  elsewhere (the full list, Station details) that isn't among them goes first. */
const chips = computed<CategoryEntry[]>(() => {
  const kind = browse.tab;
  const row = dedupe([
    ...(pinned.value[kind] ? [pinned.value[kind]] : []),
    ...rowRecents.value[kind].map((p) => entryFor(kind, p)),
    ...entries.value[kind].slice(0, ROW_POPULAR),
  ]);
  const picked = browse.picks[kind];
  return picked && !row.some((e) => e.value === picked.value) ? [entryFor(kind, picked), ...row] : row;
});

/** Suggestions at the top of the full list. */
const suggested = computed(() => {
  const kind = browse.tab;
  const own = pinned.value[kind];
  const note = kind === "countries" ? t("browse.yourCountry") : t("browse.yourLanguage");
  return dedupe([...(own ? [own] : []), ...browse.recentPicks[kind].map((p) => entryFor(kind, p))]).map((entry) => ({
    entry,
    note: entry === own ? note : "",
  }));
});

const showAll = ref(false);
const allChip = ref<HTMLButtonElement | null>(null);

function openAll() {
  showAll.value = true;
}

function closeAll() {
  showAll.value = false;
  refreshRowRecents();
  void nextTick(() => {
    allChip.value?.focus({ preventScroll: true });
    // Show the picked chip, which may have just been put first.
    allChip.value?.parentElement?.scrollTo({ left: 0 });
  });
}

function pickFromList(e: CategoryEntry) {
  browse.togglePick(browse.tab, e);
  closeAll();
}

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
    let offset = append ? nextOffset : 0;
    let page: Station[] = [];
    let more = true;
    // A page may hold nothing but TV channels.
    for (let tries = 0; more && !page.length && tries < MAX_EMPTY_PAGES; tries++) {
      const listed = await api.searchStations({ ...browse.searchQuery, limit: PAGE, offset });
      if (id !== requestId) return;
      offset += listed.length;
      more = listed.length >= PAGE;
      page = listed.filter((s) => !hasVideo(s.codec));
    }
    nextOffset = offset;
    if (append) {
      const seen = new Set(results.value.map((s) => s.stationuuid));
      results.value = [...results.value, ...page.filter((s) => !seen.has(s.stationuuid))];
    } else {
      results.value = page;
      listEl.value?.scrollTo({ top: 0 });
    }
    hasMore.value = more;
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
    surpriseError.value = null;
    clearTimeout(timer);
    timer = setTimeout(() => void search(), 300);
  },
  { deep: true },
);
watch(
  () => browse.tab,
  (t) => {
    showAll.value = false;
    refreshRowRecents();
    void loadCategories(t);
  },
);

/** A link typed into the search box goes along to Add station. */
function addByUrl() {
  emit("add", looksLikeLink(browse.query) ? browse.query.trim() : undefined);
}

function searchNow() {
  clearTimeout(timer);
  void search();
}

const chipScroll = useDragScroll();

// Stay on Browse so the user can sample several stations in a row.
let plays = 0;
function play(s: Station) {
  plays++;
  void player.play(s);
}

/** "Surprise me": plays a random station from the current search, picks and filters. */
const surprising = ref(false);
const surpriseError = ref<string | null>(null);
const surprised = new Set<string>();
async function surprise() {
  if (surprising.value) return;
  surprising.value = true;
  surpriseError.value = null;
  const before = player.station?.stationuuid ?? null;
  const playsBefore = plays;
  try {
    const listed = await api.searchStations({ ...browse.searchQuery, order: "random", limit: PAGE });
    const page = listed.filter((s) => !hasVideo(s.codec));
    // The user started a station meanwhile: theirs wins.
    if (plays !== playsBefore || (player.station?.stationuuid ?? null) !== before) return;
    const pick = pickSurprise(page, before, surprised);
    if (!pick) {
      surpriseError.value = t("browse.noStations");
      return;
    }
    surprised.add(pick.stationuuid);
    // The only match may be the station that is already playing.
    if (pick.stationuuid !== before || !player.isActive) play(pick);
  } catch (e) {
    surpriseError.value = errorText(e);
  } finally {
    surprising.value = false;
  }
}

onMounted(() => {
  void search();
  void loadCategories(browse.tab);
  void systemPlace().then((p) => (place.value = p));
});
const searchInput = ref<HTMLInputElement | null>(null);
onActivated(() => {
  refreshRowRecents();
  if (browse.focusSearch) {
    browse.focusSearch = false;
    showAll.value = false;
    void nextTick(() => searchInput.value?.focus());
  }
});
</script>

<template>
  <main class="relative flex h-full flex-col gap-3.5 p-5">
    <!-- Hidden, not removed, under the full list: the results keep their scroll position. -->
    <div class="contents" :class="{ invisible: showAll }" :inert="showAll">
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
        ref="searchInput"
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
      :class="{ 'cursor-grabbing select-none': chipScroll.dragging.value }"
      @wheel="chipScroll.onWheel"
      @pointerdown="chipScroll.onPointerDown"
      @click.capture="chipScroll.onClickCapture"
    >
      <button ref="allChip" class="chip gap-1.5 px-3!" aria-haspopup="dialog" @click="openAll">
        <AppIcon name="list" :size="15" />
        {{ t(ALL_LABEL[browse.tab]) }}
      </button>
      <span class="my-1.5 w-px shrink-0 bg-line" aria-hidden="true" />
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

    <button
      class="pill-button shrink-0 justify-center font-semibold disabled:opacity-50"
      :disabled="!loading && !error && results.length === 0"
      :aria-busy="surprising"
      @click="surprise"
    >
      <AppIcon name="dice" :size="16" class="shrink-0 text-accent" />
      {{ t("browse.surpriseMe") }}
    </button>
    <p v-if="surpriseError" class="m-0 shrink-0 px-1 text-[13px] text-favorite" role="alert">{{ surpriseError }}</p>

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
        class="flex min-h-0 grow flex-col scroll-list transition-opacity"
        :class="loading && !appending ? 'opacity-50' : ''"
        :aria-busy="loading"
      >
        <p v-if="error" class="px-1 text-[13px] text-favorite">{{ error }}</p>
        <p v-else-if="loading && results.length === 0" class="px-1 text-[13px] text-muted">
          {{ t("common.loading") }}
        </p>
        <div v-else-if="!loading && results.length === 0" class="flex flex-col items-start gap-3 px-1 pt-2">
          <p class="m-0 text-[13px] leading-normal text-muted">
            {{ t("browse.noStations") }} {{ t("customStation.browseHint") }}
          </p>
          <button class="pill-button" @click="addByUrl">
            <AppIcon name="plus" :size="16" />{{ t("customStation.addByUrl") }}
          </button>
        </div>
        <StationRow
          v-for="s in results"
          :key="s.stationuuid"
          :station="s"
          :playing="player.station?.stationuuid === s.stationuuid && player.isActive"
          with-favorite
          @play="play"
          @open="emit('open', $event)"
          @favorite="library.toggleFavorite"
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
    </div>

    <CategoryPicker
      v-if="showAll"
      :kind="browse.tab"
      :entries="entries[browse.tab]"
      :suggested="suggested"
      :picked="browse.picks[browse.tab]?.value ?? null"
      :error="categoryError"
      @pick="pickFromList"
      @close="closeAll"
      @retry="loadCategories(browse.tab)"
    />
  </main>
</template>
