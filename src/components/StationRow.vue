<script setup lang="ts">
import { stationMeta } from "../lib/station";
import type { Station } from "../lib/types";
import AppIcon from "./AppIcon.vue";
import StationTile from "./StationTile.vue";

// Rows are shrink-0: in a long scrolling list, flex would otherwise squeeze them below 52 px.
defineProps<{ station: Station; playing?: boolean }>();
defineEmits<{ play: [Station] }>();
</script>

<template>
  <div class="flex h-[52px] shrink-0 items-center gap-3 border-b border-divider px-1">
    <StationTile :name="station.name" :favicon="station.favicon" :seed="station.stationuuid" :size="38" :radius="12" />
    <span class="flex min-w-0 grow flex-col">
      <span class="truncate text-sm font-semibold">{{ station.name }}</span>
      <span class="truncate text-xs text-muted">{{ stationMeta(station) }}</span>
    </span>
    <button
      class="flex size-9 shrink-0 items-center justify-center rounded-full border border-line text-fg"
      :class="playing ? 'bg-accent text-white! border-accent' : ''"
      :aria-label="`Play ${station.name}`"
      @click="$emit('play', station)"
    >
      <AppIcon name="play" :size="12" />
    </button>
  </div>
</template>
