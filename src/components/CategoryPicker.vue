<script setup lang="ts">
import { computed, nextTick, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { i18n } from "../i18n";
import type { CategoryEntry, CategoryTab } from "../stores/browse";
import AppIcon from "./AppIcon.vue";

/** Browse's full list (drawn over Browse, which hides its own content meanwhile so the window's glow
 *  shows through). Genres, countries or languages: a filter box, suggestions (the user's own
 *  country or language, recent picks), then everything A to Z with letter headers and station counts. */
const props = defineProps<{
  kind: CategoryTab;
  entries: CategoryEntry[];
  /** Shown first when the filter is empty, with an optional note ("Your country", "Recent"). */
  suggested: { entry: CategoryEntry; note: string }[];
  picked: string | null;
  error: string | null;
}>();
const emit = defineEmits<{ pick: [CategoryEntry]; close: []; retry: [] }>();
const { t } = useI18n();

const TITLE = { tags: "browse.allGenres", countries: "browse.allCountries", languages: "browse.allLanguages" } as const;
const PLACEHOLDER = {
  tags: "browse.filterGenres",
  countries: "browse.filterCountries",
  languages: "browse.filterLanguages",
} as const;

const filter = ref("");
const input = ref<HTMLInputElement | null>(null);

/** Case- and accent-insensitive: "cote" finds Côte d'Ivoire, "osterr" finds Österreich. */
function fold(s: string): string {
  return s.normalize("NFD").replace(/\p{M}/gu, "").toLocaleLowerCase();
}

const collator = computed(() => new Intl.Collator(i18n.global.locale.value, { sensitivity: "base", numeric: true }));
const numbers = computed(() => new Intl.NumberFormat(i18n.global.locale.value));

const sorted = computed(() => [...props.entries].sort((a, b) => collator.value.compare(a.text, b.text)));

/** Letter for the A–Z headers, or null for scripts without letters to group by (Chinese, Japanese). */
function letterOf(text: string): string | null {
  const first = [...text.trim()][0] ?? "";
  const upper = first.toLocaleUpperCase(i18n.global.locale.value);
  return upper !== first.toLocaleLowerCase(i18n.global.locale.value) ? upper : null;
}

interface Section {
  key: string;
  header: string | null;
  rows: { entry: CategoryEntry; note?: string }[];
}

const sections = computed<Section[]>(() => {
  const q = fold(filter.value.trim());
  if (q) {
    // Names that start with the text first, then names with a word starting with it, then the rest.
    const rank = (e: CategoryEntry): number => {
      const names = [fold(e.text), fold(e.label), e.code?.toLowerCase() ?? ""];
      if (names.some((n) => n.startsWith(q))) return 0;
      if (names.some((n) => n.split(/[\s\-'’()]+/).some((w) => w.startsWith(q)))) return 1;
      if (names.some((n) => n.includes(q))) return 2;
      return 3;
    };
    const hits = sorted.value.map((e) => ({ e, r: rank(e) })).filter((x) => x.r < 3);
    hits.sort((a, b) => a.r - b.r);
    return hits.length ? [{ key: "hits", header: null, rows: hits.map((x) => ({ entry: x.e })) }] : [];
  }

  const out: Section[] = [];
  if (props.suggested.length)
    out.push({ key: "suggested", header: t("browse.suggested"), rows: props.suggested.map((s) => ({ ...s })) });
  let current: Section | null = null;
  for (const entry of sorted.value) {
    const letter = letterOf(entry.text);
    const same =
      current &&
      (current.header === letter || (current.header && letter && collator.value.compare(current.header, letter) === 0));
    if (!current || !same) {
      current = { key: `l-${out.length}`, header: letter, rows: [] };
      out.push(current);
    }
    current.rows.push({ entry });
  }
  return out;
});

const empty = computed(() => filter.value.trim() !== "" && sections.value.length === 0);

function onKeydown(e: KeyboardEvent) {
  if (e.key !== "Escape") return;
  e.preventDefault();
  if (filter.value) filter.value = "";
  else emit("close");
}

/** Enter takes the only match, or the first one when the text is a whole name. */
function onEnter() {
  const rows = sections.value[0]?.rows ?? [];
  if (!filter.value.trim() || rows.length === 0) return;
  if (rows.length === 1 || fold(rows[0].entry.text) === fold(filter.value.trim())) emit("pick", rows[0].entry);
}

onMounted(() => void nextTick(() => input.value?.focus()));
</script>

<template>
  <section
    class="absolute inset-0 z-20 flex flex-col gap-3.5 p-5"
    role="dialog"
    :aria-label="t(TITLE[kind])"
    @keydown="onKeydown"
  >
    <header class="flex h-11 shrink-0 items-center gap-2">
      <button class="icon-button" :aria-label="t('common.back')" @click="emit('close')">
        <AppIcon name="back" />
      </button>
      <h1 class="m-0 grow text-center text-[17px] font-bold">{{ t(TITLE[kind]) }}</h1>
      <span class="size-11 shrink-0" aria-hidden="true" />
    </header>

    <label
      class="flex h-11 shrink-0 items-center gap-2.5 rounded-full border px-4 text-muted focus-within:border-accent"
      :style="{ background: 'var(--ag-surface)', borderColor: 'var(--ag-surface-border)' }"
    >
      <AppIcon name="search" :size="16" />
      <span class="sr-only">{{ t(PLACEHOLDER[kind]) }}</span>
      <input
        ref="input"
        v-model="filter"
        type="search"
        class="min-w-0 grow bg-transparent text-sm text-fg outline-none placeholder:text-muted"
        :placeholder="t(PLACEHOLDER[kind])"
        autocomplete="off"
        spellcheck="false"
        @keydown.enter.prevent="onEnter"
      />
    </label>

    <div class="-mx-2 flex min-h-0 grow flex-col overflow-y-auto px-2">
      <p v-if="error" class="m-0 flex items-center gap-2 px-1 text-[13px] text-favorite">
        {{ t("browse.cantLoadList") }}
        <button class="underline" @click="emit('retry')">{{ t("common.retry") }}</button>
      </p>
      <p v-else-if="entries.length === 0" class="m-0 px-1 text-[13px] text-muted">{{ t("common.loading") }}</p>
      <p v-else-if="empty" class="m-0 px-1 text-[13px] text-muted">
        {{ t("browse.noMatch", { query: filter.trim() }) }}
      </p>
      <div v-for="s in sections" :key="s.key" role="group" :aria-label="s.header ?? undefined">
        <h2 v-if="s.header" class="m-0 px-1 pt-3 pb-1 text-[12px] font-semibold tracking-wide text-muted">
          {{ s.header }}
        </h2>
        <button
          v-for="row in s.rows"
          :key="`${s.key}:${row.entry.value}`"
          class="flex h-11 w-full items-center gap-3 rounded-xl px-2 text-left text-[14px] transition-colors hover:bg-surface"
          :class="picked === row.entry.value ? 'font-semibold text-fg' : 'text-fg'"
          :aria-pressed="picked === row.entry.value"
          @click="emit('pick', row.entry)"
        >
          <span class="min-w-0 grow truncate">
            {{ row.entry.text }}
            <span v-if="row.note" class="ml-1.5 text-[12px] font-normal text-muted">{{ row.note }}</span>
          </span>
          <span v-if="row.entry.count > 0" class="shrink-0 text-[12px] text-muted tabular-nums">
            <span aria-hidden="true">{{ numbers.format(row.entry.count) }}</span>
            <span class="sr-only">{{ t("browse.stationCount", { n: numbers.format(row.entry.count) }) }}</span>
          </span>
          <span class="flex w-4 shrink-0 justify-center text-accent">
            <AppIcon v-if="picked === row.entry.value" name="check" :size="16" />
          </span>
        </button>
      </div>
    </div>
  </section>
</template>
