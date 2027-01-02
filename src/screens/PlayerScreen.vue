<script setup lang="ts">
import { computed, nextTick, ref } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../components/AppIcon.vue";
import DeleteStationDialog from "../components/DeleteStationDialog.vue";
import FavoritesList from "../components/FavoritesList.vue";
import RecentList from "../components/RecentList.vue";
import SleepTimer from "../components/SleepTimer.vue";
import StationTile from "../components/StationTile.vue";
import WaveBars from "../components/WaveBars.vue";
import { isCustom } from "../lib/customStation";
import { errorText } from "../lib/errors";
import { formatLabel, stationMeta } from "../lib/station";
import type { Station } from "../lib/types";
import { useBrowseStore } from "../stores/browse";
import { useLibraryStore } from "../stores/library";
import { usePlayerStore } from "../stores/player";

const emit = defineEmits<{
  navigate: ["browse" | "history" | "station" | "settings"];
  open: [Station];
  add: [];
}>();

const player = usePlayerStore();
const library = useLibraryStore();
const browse = useBrowseStore();

/** Browse opens ready to type: it is the only way to the search. */
function openBrowse() {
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

/** The station the delete dialog asks about: the current one or one in the Recent list. */
const deleting = ref<Station | null>(null);
const deleteDialog = ref<InstanceType<typeof DeleteStationDialog> | null>(null);
/** Only the heart animates the favorites list; the saved list appears at once when the app opens. */
const animateFavorites = ref(false);
/** A station added by URL exists only in the favorites, so taking its heart away deletes it: ask first. */
async function toggleFavorite(s: Station) {
  animateFavorites.value = true;
  if (!isCustom(s) || !library.isFavorite(s.stationuuid)) return library.toggleFavorite(s);
  deleting.value = s;
  await nextTick();
  deleteDialog.value?.open();
}
</script>

<template>
  <main class="flex h-full flex-col gap-4 p-5">
    <header class="flex h-11 shrink-0 items-center gap-2">
      <button class="pill-button" @click="openBrowse">
        <AppIcon name="menu" :size="16" />{{ t("player.browse") }}
      </button>
      <span class="grow" />
      <SleepTimer />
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
        <!-- The negative margins line the icon up with the card's edge and give the name more room. -->
        <button
          v-if="player.station"
          class="relative -mr-[11px] -ml-3.5 flex size-11 shrink-0 items-center justify-center rounded-full"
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

    <div class="flex shrink-0 items-center justify-between px-1">
      <h2 class="m-0 flex gap-5 text-[17px]">
        <button
          v-for="list in ['favorites', 'recent'] as const"
          :key="list"
          class="relative -my-2.5 flex h-11 items-center font-bold"
          :class="library.playerList === list ? 'text-fg' : 'text-muted/85 dark:text-muted/65'"
          :aria-pressed="library.playerList === list"
          @click="library.playerList = list"
        >
          {{ t(`player.${list}`) }}
          <span
            v-if="library.playerList === list"
            class="absolute inset-x-0 bottom-1 h-0.5 rounded-full bg-accent"
            aria-hidden="true"
          />
        </button>
      </h2>
      <!-- Just a quiet plus, centered over the play buttons below; the hit area is still 44 px. -->
      <button
        v-if="library.playerList === 'favorites'"
        class="-my-2.5 -mr-1 flex size-11 shrink-0 items-center justify-center rounded-full text-muted"
        :aria-label="t('customStation.addByUrl')"
        :title="t('customStation.addByUrl')"
        @click="emit('add')"
      >
        <AppIcon name="plus" :size="20" />
      </button>
    </div>

    <FavoritesList
      v-if="library.playerList === 'favorites'"
      class="-mt-1.5 min-h-0 grow"
      :animate="animateFavorites"
      @open="emit('open', $event)"
    />
    <RecentList v-else class="-mt-1.5 min-h-0 grow" @open="emit('open', $event)" @favorite="toggleFavorite" />

    <DeleteStationDialog v-if="deleting" ref="deleteDialog" :station="deleting" />
  </main>
</template>
