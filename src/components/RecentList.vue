<script setup lang="ts">
/** The player's recently played stations, the last one on top. The order is when they were played, so
 *  unlike the favorites this list can't be sorted. */
import { useI18n } from "vue-i18n";
import type { Station } from "../lib/types";
import { useLibraryStore } from "../stores/library";
import { usePlayerStore } from "../stores/player";
import StationRow from "./StationRow.vue";

const emit = defineEmits<{ open: [Station]; favorite: [Station] }>();

const library = useLibraryStore();
const player = usePlayerStore();
const { t } = useI18n();
</script>

<template>
  <TransitionGroup tag="div" name="recent" class="relative flex flex-col gap-1 scroll-list">
    <StationRow
      v-for="s in library.recents"
      :key="s.stationuuid"
      class="recent-row"
      :station="s"
      :playing="player.station?.stationuuid === s.stationuuid && player.isActive"
      with-favorite
      @play="player.play"
      @open="emit('open', $event)"
      @favorite="emit('favorite', $event)"
    />
    <p v-if="library.recents.length === 0" key="empty" class="px-1 text-[13px] text-muted">
      {{ t("player.recentEmpty") }}
    </p>
  </TransitionGroup>
</template>

<style scoped>
/* A station that starts playing glides to the top, solid so names don't show through each other. */
.recent-move {
  transition: transform 200ms cubic-bezier(0.2, 0, 0, 1);
}
.recent-row.recent-move:first-child {
  position: relative;
  z-index: 1;
  border-radius: 14px;
  background: var(--ag-dialog);
}

@media (prefers-reduced-motion: reduce) {
  .recent-move {
    transition: none;
  }
}
</style>
