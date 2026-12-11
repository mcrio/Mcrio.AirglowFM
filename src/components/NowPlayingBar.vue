<script setup lang="ts">
/** Compact now-playing strip at the bottom of secondary screens (Equalizer in the design). */
import { useI18n } from "vue-i18n";
import { usePlayerStore } from "../stores/player";
import AppIcon from "./AppIcon.vue";
import StationTile from "./StationTile.vue";

const emit = defineEmits<{ open: [] }>();
const player = usePlayerStore();
const { t } = useI18n();
</script>

<template>
  <div
    v-if="player.station"
    class="mt-auto flex h-14 shrink-0 items-center gap-3 rounded-[18px] border px-2.5"
    :style="{ background: 'var(--ag-surface)', borderColor: 'var(--ag-surface-border)' }"
  >
    <button class="flex min-w-0 grow items-center gap-3 text-left text-fg" :aria-label="t('nowPlaying.openPlayer')" @click="emit('open')">
      <StationTile
        :name="player.station.name"
        :favicon="player.station.favicon"
        :seed="player.station.stationuuid"
        :size="36"
        :radius="10"
      />
      <span class="flex min-w-0 grow flex-col">
        <span class="truncate text-[13px] font-semibold">{{ player.station.name }}</span>
        <span class="truncate text-xs text-muted">
          {{
            player.state === "connecting"
              ? t("common.connecting")
              : player.state === "reconnecting"
                ? t("common.reconnecting")
                : (player.title ?? (player.isActive ? t("nowPlaying.live") : t("nowPlaying.stopped")))
          }}
        </span>
      </span>
    </button>
    <!-- 36 px disc as drawn, inside a 44 px hit area. -->
    <button
      class="-mx-1 flex size-11 shrink-0 items-center justify-center rounded-full"
      :aria-label="player.isActive ? t('common.stop') : t('common.play')"
      @click="player.togglePlay()"
    >
      <span class="flex size-9 items-center justify-center rounded-full bg-fg text-bg">
        <AppIcon :name="player.isActive ? 'pause' : 'play'" :size="14" />
      </span>
    </button>
  </div>
</template>
