<script setup lang="ts">
import AppIcon from "../components/AppIcon.vue";
import ToggleSwitch from "../components/ToggleSwitch.vue";
import { BITRATE_OPTIONS, CODEC_OPTIONS, SORT_OPTIONS, useBrowseStore } from "../stores/browse";

/** Sort, codec, minimum bitrate and hide-broken for Browse. Changes apply (and are saved) at once. */
const emit = defineEmits<{ navigate: ["browse"] }>();
const browse = useBrowseStore();
</script>

<template>
  <main class="flex h-full flex-col gap-5 p-5">
    <header class="flex h-11 shrink-0 items-center gap-2">
      <button class="icon-button" aria-label="Back to Browse" @click="emit('navigate', 'browse')">
        <AppIcon name="back" />
      </button>
      <h1 class="m-0 grow text-center text-[17px] font-bold">Filters</h1>
      <button class="h-11 w-[52px] shrink-0 text-[13px] text-muted" @click="browse.resetFilters()">Clear</button>
    </header>

    <div class="flex min-h-0 grow flex-col gap-5 overflow-y-auto">
      <section class="flex flex-col gap-2.5" aria-labelledby="filter-sort">
        <h2 id="filter-sort" class="m-0 text-[13px] font-semibold tracking-[0.04em] text-muted">SORT BY</h2>
        <div class="flex flex-wrap gap-2">
          <button
            v-for="o in SORT_OPTIONS"
            :key="o.value"
            class="chip"
            :class="{ 'chip-on': browse.filters.order === o.value }"
            :aria-pressed="browse.filters.order === o.value"
            @click="browse.setFilters({ order: o.value })"
          >
            {{ o.label }}
          </button>
        </div>
      </section>

      <section class="flex flex-col gap-2.5" aria-labelledby="filter-codec">
        <h2 id="filter-codec" class="m-0 text-[13px] font-semibold tracking-[0.04em] text-muted">CODEC</h2>
        <div class="flex flex-wrap gap-2">
          <button
            v-for="c in [null, ...CODEC_OPTIONS]"
            :key="c ?? 'any'"
            class="chip"
            :class="{ 'chip-on': browse.filters.codec === c }"
            :aria-pressed="browse.filters.codec === c"
            @click="browse.setFilters({ codec: c })"
          >
            {{ c ?? "Any" }}
          </button>
        </div>
      </section>

      <section class="flex flex-col gap-2.5" aria-labelledby="filter-bitrate">
        <h2 id="filter-bitrate" class="m-0 text-[13px] font-semibold tracking-[0.04em] text-muted">MINIMUM BITRATE</h2>
        <div class="flex flex-wrap gap-2">
          <button
            v-for="b in [0, ...BITRATE_OPTIONS]"
            :key="b"
            class="chip"
            :class="{ 'chip-on': browse.filters.bitrateMin === b }"
            :aria-pressed="browse.filters.bitrateMin === b"
            @click="browse.setFilters({ bitrateMin: b })"
          >
            {{ b ? `${b} kbps` : "Any" }}
          </button>
        </div>
      </section>

      <div
        class="flex shrink-0 items-center gap-3 rounded-[18px] border px-4 py-3"
        :style="{ background: 'var(--ag-surface)', borderColor: 'var(--ag-surface-border)' }"
      >
        <span class="flex grow flex-col gap-0.5">
          <span class="text-sm font-semibold">Hide broken stations</span>
          <span class="text-xs text-muted">Skips streams that failed their last check</span>
        </span>
        <ToggleSwitch
          :checked="browse.filters.hideBroken"
          label="Hide broken stations"
          @toggle="browse.setFilters({ hideBroken: !browse.filters.hideBroken })"
        />
      </div>
    </div>

    <button
      class="flex h-12 shrink-0 items-center justify-center rounded-full bg-fg text-[15px] font-bold text-bg"
      @click="emit('navigate', 'browse')"
    >
      Show stations
    </button>
  </main>
</template>
