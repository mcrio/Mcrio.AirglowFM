<script setup lang="ts">
import { useI18n } from "vue-i18n";
import { stationMeta } from "../lib/station";
import type { Station } from "../lib/types";
import { useLibraryStore } from "../stores/library";
import AppIcon from "./AppIcon.vue";
import StationTile from "./StationTile.vue";

// Rows are shrink-0: in a long scrolling list, flex would otherwise squeeze them below 52 px.
// Pressing the logo or name opens Station details; `withFavorite` adds the heart from the Browse design
// (also in the Recent list); what it does is up to the parent, since a station added by URL asks first.
// `sortable` and `dragging` are for the favorites (FavoritesList): the grip shows only while the row is dragged.
defineProps<{
  station: Station;
  playing?: boolean;
  withFavorite?: boolean;
  sortable?: boolean;
  dragging?: boolean;
}>();
defineEmits<{ play: [Station]; open: [Station]; favorite: [Station] }>();
const library = useLibraryStore();
const { t } = useI18n();
</script>

<template>
  <div class="flex h-[52px] shrink-0 items-center gap-3 border-b border-divider px-1" :class="{ 'is-dragging': dragging }">
    <button
      class="flex h-full min-w-0 grow items-center gap-3 text-left text-fg"
      :aria-label="t('stationRow.details', { name: station.name })"
      :aria-keyshortcuts="sortable ? 'Alt+ArrowUp Alt+ArrowDown' : undefined"
      @click="$emit('open', station)"
    >
      <StationTile
        :name="station.name"
        :favicon="station.favicon"
        :seed="station.stationuuid"
        :size="38"
        :radius="12"
      />
      <span class="flex min-w-0 grow flex-col">
        <span class="truncate text-sm font-semibold">{{ station.name }}</span>
        <span class="truncate text-xs text-muted">{{ stationMeta(station) }}</span>
      </span>
    </button>
    <AppIcon v-if="dragging" name="grip" :size="18" class="shrink-0 text-muted" />
    <button
      v-if="withFavorite"
      class="flex size-9 shrink-0 items-center justify-center rounded-full"
      :class="library.isFavorite(station.stationuuid) ? 'text-favorite' : 'text-muted'"
      :aria-label="
        library.isFavorite(station.stationuuid)
          ? t('stationRow.removeFavorite', { name: station.name })
          : t('stationRow.addFavorite', { name: station.name })
      "
      :aria-pressed="library.isFavorite(station.stationuuid)"
      @click="$emit('favorite', station)"
    >
      <AppIcon name="heart" :size="18" :filled="library.isFavorite(station.stationuuid)" />
    </button>
    <button
      class="flex size-9 shrink-0 items-center justify-center rounded-full border border-line text-fg"
      :class="playing ? 'bg-accent text-white! border-accent' : ''"
      :aria-label="t('stationRow.play', { name: station.name })"
      @click="$emit('play', station)"
    >
      <AppIcon name="play" :size="12" />
    </button>
  </div>
</template>
