<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../components/AppIcon.vue";
import NowPlayingBar from "../components/NowPlayingBar.vue";
import StationTile from "../components/StationTile.vue";
import { api } from "../lib/api";
import { dayLabel, groupByDay, type HistoryEntry, MAX_HISTORY, searchUrl, splitLine } from "../lib/history";
import { useHistoryStore } from "../stores/history";

/** Song history, behind the clock on the player: songs heard by day, with copy and online search. */
const emit = defineEmits<{ back: []; navigate: ["player"] }>();

const { t, locale } = useI18n();
const history = useHistoryStore();

const PAGE = 100;
const shown = ref(PAGE);
const openId = ref<string | null>(null);
const copiedId = ref<string | null>(null);
const notice = ref<string | null>(null);
const confirmDialog = ref<HTMLDialogElement | null>(null);

// Keeps "Today" right when the screen stays open past midnight.
const now = ref(Date.now());
const clock = setInterval(() => (now.value = Date.now()), 60_000);
onBeforeUnmount(() => clearInterval(clock));

const days = computed(() =>
  groupByDay(history.entries.slice(0, shown.value)).map(({ day, entries }) => ({
    day,
    label: dayLabel(day, now.value, locale.value),
    rows: entries.map((entry) => {
      const song = entry.line === null ? null : splitLine(entry.line);
      return {
        entry,
        title: song?.title ?? entry.station.name,
        meta: song ? [song.artist, entry.station.name].filter(Boolean).join(" · ") : t("history.noSongInfo"),
        time: new Date(entry.at).toLocaleTimeString(locale.value, { timeStyle: "short" }),
      };
    }),
  })),
);

function toggle(id: string) {
  openId.value = openId.value === id ? null : id;
  copiedId.value = null;
  notice.value = null;
}

async function copy(entry: HistoryEntry) {
  notice.value = null;
  try {
    await api.copyText(entry.line ?? "");
    copiedId.value = entry.id;
  } catch (e) {
    notice.value = t("history.copyFailed", { error: String(e) });
  }
}

async function search(entry: HistoryEntry) {
  notice.value = null;
  try {
    await api.openUrl(searchUrl(entry.line ?? ""));
  } catch (e) {
    notice.value = t("history.searchFailed", { error: String(e) });
  }
}

function clear() {
  history.clear();
  confirmDialog.value?.close();
}
</script>

<template>
  <main class="flex h-full flex-col gap-3.5 p-5">
    <header class="flex h-11 shrink-0 items-center gap-2">
      <button class="icon-button" :aria-label="t('common.backToPlayer')" @click="emit('back')">
        <AppIcon name="back" />
      </button>
      <h1 class="m-0 min-w-0 grow truncate text-center text-[17px] font-bold">{{ t("history.title") }}</h1>
      <button
        v-if="history.entries.length"
        class="icon-button"
        :aria-label="t('history.clear')"
        @click="confirmDialog?.showModal()"
      >
        <AppIcon name="trash" />
      </button>
      <span v-else class="size-11 shrink-0" />
    </header>

    <div v-if="history.entries.length" class="flex min-h-0 grow flex-col gap-3.5 scroll-list">
      <section v-for="d in days" :key="d.day" class="flex shrink-0 flex-col" :aria-label="d.label">
        <h2 class="m-0 px-1 pb-0.5 text-[13px] font-semibold text-muted">{{ d.label }}</h2>
        <div v-for="r in d.rows" :key="r.entry.id" class="border-b border-divider">
          <component
            :is="r.entry.line === null ? 'div' : 'button'"
            class="flex h-[53px] w-full items-center gap-3 px-1 text-left"
            :class="r.entry.line === null ? 'text-muted' : 'text-fg'"
            :aria-expanded="r.entry.line === null ? undefined : openId === r.entry.id"
            @click="r.entry.line !== null && toggle(r.entry.id)"
          >
            <StationTile
              :name="r.entry.station.name"
              :favicon="r.entry.station.favicon"
              :seed="r.entry.station.stationuuid"
              :size="38"
              :radius="12"
            />
            <span class="flex min-w-0 grow flex-col">
              <span
                class="truncate text-sm"
                :class="r.entry.line === null ? 'font-medium' : 'font-semibold'"
                :title="r.title"
              >
                {{ r.title }}
              </span>
              <span class="truncate text-xs text-muted" :title="r.meta">{{ r.meta }}</span>
            </span>
            <span v-if="history.currentId === r.entry.id" class="shrink-0 text-xs font-bold text-live">
              {{ t("history.now") }}
            </span>
            <span v-else class="shrink-0 text-xs text-muted">{{ r.time }}</span>
            <AppIcon
              v-if="r.entry.line !== null"
              name="chevronDown"
              :size="14"
              class="shrink-0 text-muted"
              :class="openId === r.entry.id ? 'rotate-180' : ''"
            />
            <span v-else class="w-3.5 shrink-0" />
          </component>
          <div v-if="openId === r.entry.id" class="px-1 pt-0.5 pb-2.5">
            <div class="flex gap-2">
              <button
                class="flex h-11 min-w-0 flex-1 items-center justify-center gap-2 rounded-full border border-line bg-control px-2 text-[13px] font-semibold text-fg"
                @click="copy(r.entry)"
              >
                <AppIcon :name="copiedId === r.entry.id ? 'check' : 'copy'" :size="16" class="shrink-0" />
                <span class="truncate" aria-live="polite">
                  {{ copiedId === r.entry.id ? t("history.copied") : t("history.copy") }}
                </span>
              </button>
              <button
                class="flex h-11 min-w-0 flex-1 items-center justify-center gap-2 rounded-full border border-line bg-control px-2 text-[13px] font-semibold text-fg"
                @click="search(r.entry)"
              >
                <AppIcon name="search" :size="16" class="shrink-0" />
                <span class="truncate">{{ t("history.search") }}</span>
              </button>
            </div>
            <p v-if="notice" class="m-0 pt-2 text-center text-xs text-favorite" role="alert">{{ notice }}</p>
          </div>
        </div>
      </section>
      <button
        v-if="history.entries.length > shown"
        class="pill-button shrink-0 self-center"
        @click="shown += PAGE"
      >
        {{ t("browse.showMore") }}
      </button>
      <p class="m-0 shrink-0 px-1 text-center text-xs leading-[1.4] text-muted">
        {{ t("history.savedHint", { n: MAX_HISTORY }) }}
      </p>
    </div>

    <div v-else class="flex min-h-0 grow flex-col items-center justify-center gap-2 px-7 text-center">
      <span
        class="mb-2 flex size-[72px] items-center justify-center rounded-[22px] border text-accent"
        :style="{ background: 'var(--ag-surface)', borderColor: 'var(--ag-surface-border)' }"
      >
        <AppIcon name="history" :size="30" />
      </span>
      <h2 class="m-0 text-[17px] font-bold">{{ t("history.empty") }}</h2>
      <p class="m-0 text-[13px] leading-normal text-muted">{{ t("history.emptyHint") }}</p>
    </div>

    <NowPlayingBar @open="emit('navigate', 'player')" />

    <!-- A native modal: keeps focus inside and closes on Escape. -->
    <dialog
      ref="confirmDialog"
      class="m-auto w-80 rounded-3xl border px-5 pt-6 pb-5 text-center text-fg backdrop:bg-(--ag-scrim)"
      :style="{
        background: 'var(--ag-dialog)',
        borderColor: 'var(--ag-surface-border)',
        boxShadow: 'var(--ag-dialog-shadow)',
      }"
      aria-labelledby="history-clear-title"
    >
      <h2 id="history-clear-title" class="m-0 text-[17px] font-bold">{{ t("history.clearTitle") }}</h2>
      <p class="mt-2 mb-5 text-[13px] leading-normal text-muted">{{ t("history.clearText") }}</p>
      <div class="flex gap-2">
        <button
          class="h-11 min-w-0 flex-1 truncate rounded-full border border-line bg-control px-3 text-[13px] font-semibold text-fg"
          @click="confirmDialog?.close()"
        >
          {{ t("history.cancel") }}
        </button>
        <button
          class="h-11 min-w-0 flex-1 truncate rounded-full bg-danger px-3 text-[13px] font-semibold text-danger-fg"
          @click="clear"
        >
          {{ t("history.clearConfirm") }}
        </button>
      </div>
    </dialog>
  </main>
</template>
