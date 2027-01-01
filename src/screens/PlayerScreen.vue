<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../components/AppIcon.vue";
import StationRow from "../components/StationRow.vue";
import StationTile from "../components/StationTile.vue";
import WaveBars from "../components/WaveBars.vue";
import { errorText } from "../lib/errors";
import { formatLabel, stationMeta } from "../lib/station";
import type { Station } from "../lib/types";
import { useBrowseStore } from "../stores/browse";
import { useLibraryStore } from "../stores/library";
import { usePlayerStore } from "../stores/player";

const emit = defineEmits<{ navigate: ["browse" | "equalizer" | "history" | "station" | "settings"]; open: [Station] }>();

const player = usePlayerStore();
const library = useLibraryStore();
const browse = useBrowseStore();

/** The magnifier opens Browse ready to type; the Browse button doesn't. */
function openSearch() {
  browse.focusSearch = true;
  emit("navigate", "browse");
}
const { t, locale } = useI18n();

const statusLine = computed(() => {
  if (player.state === "error") return player.error ? errorText(player.error) : t("player.cantPlay");
  if (player.state === "connecting") return t("common.connecting");
  if (player.state === "reconnecting") return t("common.reconnecting");
  return formatLabel(player.codec, player.bitrateKbps);
});
const volumeLabel = computed(() =>
  player.muted || player.volume === 0
    ? t("player.muted")
    : (player.volume / 100).toLocaleString(locale.value, { style: "percent" }),
);
const isFavorite = computed(() => library.isFavorite(player.station?.stationuuid));

/** Only the heart animates the favorites list; the saved list appears at once when the app opens. */
const animateFavorites = ref(false);
function toggleFavorite(station: Station) {
  animateFavorites.value = true;
  library.toggleFavorite(station);
}
</script>

<template>
  <main class="flex h-full flex-col gap-4 p-5">
    <header class="flex h-11 shrink-0 items-center gap-2">
      <button class="pill-button" @click="emit('navigate', 'browse')">
        <AppIcon name="menu" :size="16" />{{ t("player.browse") }}
      </button>
      <span class="grow" />
      <button class="icon-button" :aria-label="t('player.searchStations')" @click="openSearch">
        <AppIcon name="search" />
      </button>
      <!-- Faint accent tint while the EQ is on, so it's noticeable without drawing the eye. -->
      <button
        class="icon-button"
        :class="player.eq.enabled ? 'border-accent/30 bg-accent/15 dark:border-accent/40 dark:bg-accent/25' : ''"
        :aria-label="player.eq.enabled ? t('player.equalizerOn') : t('player.equalizerOff')"
        @click="emit('navigate', 'equalizer')"
      >
        <AppIcon name="eq" />
      </button>
      <button class="icon-button" :aria-label="t('history.title')" @click="emit('navigate', 'history')">
        <AppIcon name="history" />
      </button>
      <button class="icon-button" :aria-label="t('settings.title')" @click="emit('navigate', 'settings')">
        <AppIcon name="gear" />
      </button>
    </header>

    <section class="glass-card flex shrink-0 flex-col gap-3.5">
      <div class="flex items-center gap-3.5">
        <!-- Logo and name together open Station details. -->
        <button
          class="flex min-w-0 grow items-center gap-3.5 text-left text-fg"
          :disabled="!player.station"
          :aria-label="t('player.stationDetails')"
          @click="emit('navigate', 'station')"
        >
          <StationTile
            :name="player.station?.name ?? 'Airglow FM'"
            :favicon="player.station?.favicon"
            :seed="player.station?.stationuuid ?? 'airglow'"
            :size="64"
            :radius="18"
          />
          <span class="flex min-w-0 grow flex-col gap-[3px]">
            <h1 class="m-0 truncate text-[22px] font-bold">{{ player.station?.name ?? t("player.pickStation") }}</h1>
            <span class="truncate text-[13px] text-muted">
              {{ player.station ? stationMeta(player.station) : t("player.pickStationHint") }}
            </span>
          </span>
        </button>
        <button
          v-if="player.station"
          class="flex size-11 shrink-0 items-center justify-center rounded-full"
          :class="isFavorite ? 'text-favorite' : 'text-muted'"
          :aria-label="isFavorite ? t('common.removeFromFavorites') : t('common.addToFavorites')"
          :aria-pressed="isFavorite"
          @click="toggleFavorite(player.station)"
        >
          <AppIcon name="heart" :size="22" :filled="isFavorite" />
        </button>
      </div>

      <div class="relative">
        <WaveBars :active="player.state === 'playing'" />
        <button
          class="absolute top-1/2 left-1/2 flex size-16 -translate-x-1/2 -translate-y-1/2 items-center justify-center rounded-full border border-white/30 dark:border-white/30"
          :style="{
            background: 'var(--ag-play-bg)',
            color: 'var(--ag-play-fg)',
            boxShadow: '0 0 0 8px var(--ag-play-ring)',
          }"
          :disabled="!player.station"
          :aria-label="player.isActive ? t('common.stop') : t('common.play')"
          @click="player.togglePlay()"
        >
          <AppIcon :name="player.isActive ? 'pause' : 'play'" :size="22" />
        </button>
      </div>

      <div class="flex flex-col items-center gap-1 text-center" aria-live="polite">
        <span class="line-clamp-2 text-[15px] font-semibold">
          {{ player.title ?? (player.station ? player.station.name : t("player.nothingPlaying")) }}
        </span>
        <span class="text-xs tracking-[0.04em] text-muted">
          <span v-if="player.state === 'playing'" class="font-bold text-live">● {{ t("player.live") }}</span>
          <template v-if="player.state === 'playing' && statusLine"> · </template>
          <span :class="player.state === 'error' ? 'text-favorite' : ''">{{ statusLine }}</span>
        </span>
      </div>

      <div class="-mt-1 -mb-2 -ml-2 flex h-11 items-center gap-2.5">
        <button
          class="flex size-11 shrink-0 items-center justify-center rounded-full text-fg"
          :aria-label="player.muted ? t('player.unmute') : t('player.mute')"
          :aria-pressed="player.muted"
          @click="player.setMuted(!player.muted)"
        >
          <AppIcon :name="player.muted || player.volume === 0 ? 'mute' : 'volume'" :size="20" />
        </button>
        <label class="flex grow items-center">
          <span class="sr-only">{{ t("player.volume") }}</span>
          <input
            class="range"
            type="range"
            min="0"
            max="100"
            :value="player.volume"
            @input="player.setVolume(Number(($event.target as HTMLInputElement).value))"
          />
        </label>
        <span class="min-w-11 shrink-0 text-right text-xs whitespace-nowrap text-muted">{{ volumeLabel }}</span>
      </div>
    </section>

    <div class="flex shrink-0 items-baseline justify-between px-1">
      <h2 class="m-0 text-[17px] font-bold">{{ t("player.favorites") }}</h2>
    </div>

    <TransitionGroup
      tag="div"
      name="favorite"
      :css="animateFavorites"
      class="relative -mt-1.5 flex min-h-0 grow flex-col gap-1 scroll-list"
    >
      <StationRow
        v-for="s in library.favorites"
        :key="s.stationuuid"
        class="favorite-row"
        :station="s"
        :playing="player.station?.stationuuid === s.stationuuid && player.isActive"
        @play="player.play"
        @open="emit('open', $event)"
      />
      <p v-if="library.favorites.length === 0" key="empty" class="favorites-empty px-1 text-[13px] text-muted">
        {{ t("player.favoritesEmpty") }}
      </p>
    </TransitionGroup>
  </main>
</template>

<style scoped>
/* A new favorite opens its space and then fades in; a removed one fades out as its space closes. */
.favorite-row.favorite-enter-active,
.favorite-row.favorite-leave-active {
  overflow: hidden;
  pointer-events: none;
}
.favorite-row.favorite-enter-active {
  transition:
    height 280ms cubic-bezier(0.2, 0, 0, 1),
    margin-top 280ms cubic-bezier(0.2, 0, 0, 1),
    opacity 220ms ease-out 80ms,
    transform 280ms cubic-bezier(0.2, 0, 0, 1) 40ms;
}
.favorite-row.favorite-leave-active {
  transition:
    height 240ms cubic-bezier(0.2, 0, 0, 1) 60ms,
    margin-top 240ms cubic-bezier(0.2, 0, 0, 1) 60ms,
    opacity 160ms ease-out,
    transform 200ms ease-in;
}
.favorite-row.favorite-enter-from,
.favorite-row.favorite-leave-to {
  height: 0;
  /* Cancels the list's 4 px gap and the row's 1 px border, which height: 0 keeps. */
  margin-top: -5px;
  opacity: 0;
  transform: translateX(-12px);
}

.favorites-empty.favorite-enter-active {
  transition: opacity 200ms ease-out 140ms;
}
/* Out of the flow, so the first favorite opens in its place rather than above it. */
.favorites-empty.favorite-leave-active {
  position: absolute;
  inset-inline: 0;
  transition: opacity 100ms ease-out;
}
.favorites-empty.favorite-enter-from,
.favorites-empty.favorite-leave-to {
  opacity: 0;
}

@media (prefers-reduced-motion: reduce) {
  .favorite-row,
  .favorites-empty {
    transition: none !important;
  }
}
</style>
