<script setup lang="ts">
import { useI18n } from "vue-i18n";
import AppIcon from "../components/AppIcon.vue";
import ToggleSwitch from "../components/ToggleSwitch.vue";
import { BITRATE_OPTIONS, CODEC_OPTIONS, SORT_OPTIONS, useBrowseStore } from "../stores/browse";

/** Sort, codec, minimum bitrate and hide-broken for Browse. Changes apply (and are saved) at once. */
const emit = defineEmits<{ navigate: ["browse"] }>();
const browse = useBrowseStore();
const { t } = useI18n();
</script>

<template>
  <main class="flex h-full flex-col gap-5 p-5">
    <header class="flex h-11 shrink-0 items-center gap-2">
      <button class="icon-button" :aria-label="t('filters.backToBrowse')" @click="emit('navigate', 'browse')">
        <AppIcon name="back" />
      </button>
      <h1 class="m-0 grow text-center text-[17px] font-bold">{{ t("filters.title") }}</h1>
      <button class="h-11 min-w-[52px] shrink-0 px-1 text-[13px] whitespace-nowrap text-muted" @click="browse.resetFilters()">
        {{ t("filters.clear") }}
      </button>
    </header>

    <div class="flex min-h-0 grow flex-col gap-5 overflow-y-auto">
      <section class="flex flex-col gap-2.5" aria-labelledby="filter-sort">
        <h2 id="filter-sort" class="m-0 text-[13px] font-semibold tracking-[0.04em] text-muted uppercase">{{ t("filters.sortBy") }}</h2>
        <div class="flex flex-wrap gap-2">
          <button
            v-for="o in SORT_OPTIONS"
            :key="o"
            class="chip"
            :class="{ 'chip-on': browse.filters.order === o }"
            :aria-pressed="browse.filters.order === o"
            @click="browse.setFilters({ order: o })"
          >
            {{ t(`filters.order.${o}`) }}
          </button>
        </div>
      </section>

      <section class="flex flex-col gap-2.5" aria-labelledby="filter-codec">
        <h2 id="filter-codec" class="m-0 text-[13px] font-semibold tracking-[0.04em] text-muted uppercase">{{ t("filters.codec") }}</h2>
        <div class="flex flex-wrap gap-2">
          <button
            v-for="c in [null, ...CODEC_OPTIONS]"
            :key="c ?? 'any'"
            class="chip"
            :class="{ 'chip-on': browse.filters.codec === c }"
            :aria-pressed="browse.filters.codec === c"
            @click="browse.setFilters({ codec: c })"
          >
            {{ c ?? t("common.any") }}
          </button>
        </div>
      </section>

      <section class="flex flex-col gap-2.5" aria-labelledby="filter-bitrate">
        <h2 id="filter-bitrate" class="m-0 text-[13px] font-semibold tracking-[0.04em] text-muted uppercase">{{ t("filters.minBitrate") }}</h2>
        <div class="flex flex-wrap gap-2">
          <button
            v-for="b in [0, ...BITRATE_OPTIONS]"
            :key="b"
            class="chip"
            :class="{ 'chip-on': browse.filters.bitrateMin === b }"
            :aria-pressed="browse.filters.bitrateMin === b"
            @click="browse.setFilters({ bitrateMin: b })"
          >
            {{ b ? t("common.kbps", { n: b }) : t("common.any") }}
          </button>
        </div>
      </section>

      <div
        class="flex shrink-0 items-center gap-3 rounded-[18px] border px-4 py-3"
        :style="{ background: 'var(--ag-surface)', borderColor: 'var(--ag-surface-border)' }"
      >
        <span class="flex grow flex-col gap-0.5">
          <span class="text-sm font-semibold">{{ t("filters.hideBroken") }}</span>
          <span class="text-xs text-muted">{{ t("filters.hideBrokenHint") }}</span>
        </span>
        <ToggleSwitch
          :checked="browse.filters.hideBroken"
          :label="t('filters.hideBroken')"
          @toggle="browse.setFilters({ hideBroken: !browse.filters.hideBroken })"
        />
      </div>
    </div>

    <button
      class="flex h-12 shrink-0 items-center justify-center rounded-full bg-fg text-[15px] font-bold text-bg"
      @click="emit('navigate', 'browse')"
    >
      {{ t("filters.showStations") }}
    </button>
  </main>
</template>
