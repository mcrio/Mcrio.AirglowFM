<script lang="ts">
// Radio Browser counts one vote per station per IP every 10 minutes; remember votes for this run.
const votedIds = new Set<string>();
</script>

<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../components/AppIcon.vue";
import DeleteStationDialog from "../components/DeleteStationDialog.vue";
import NowPlayingBar from "../components/NowPlayingBar.vue";
import StationTile from "../components/StationTile.vue";
import { api } from "../lib/api";
import { isCustom } from "../lib/customStation";
import { errorText } from "../lib/errors";
import { countryName, stationLanguages } from "../lib/names";
import { listedCodec } from "../lib/station";
import type { Station } from "../lib/types";
import { useBrowseStore } from "../stores/browse";
import { useLibraryStore } from "../stores/library";
import { usePlayerStore } from "../stores/player";

/** Station details: homepage, language, stream, last check, tags, vote and copy stream link. A station
 *  added by URL has only its stream and link, which can be edited or deleted. */
const props = defineProps<{ station: Station }>();
const emit = defineEmits<{ back: []; navigate: ["player" | "browse"]; edit: [Station] }>();

const library = useLibraryStore();
const player = usePlayerStore();
const browse = useBrowseStore();
const { t, locale } = useI18n();

// Favorites and recents are saved copies, so fetch the current record (votes, last check) on open.
const station = ref<Station>(props.station);
const custom = isCustom(props.station);
const deleteDialog = ref<InstanceType<typeof DeleteStationDialog> | null>(null);
onMounted(async () => {
  if (custom) return;
  try {
    const [fresh] = await api.stationsByUuid([props.station.stationuuid]);
    if (!fresh) return;
    station.value = fresh;
    library.refresh(fresh);
    if (player.station?.stationuuid === fresh.stationuuid) player.station = fresh;
  } catch {
    // Offline: the saved copy is good enough.
  }
});

const isFavorite = computed(() => library.isFavorite(station.value.stationuuid));

// Same rule as the player and the media controls: connecting or reconnecting counts as playing,
// and pausing a live stream stops it. Colors match the play button on StationRow.
const isThisPlaying = computed(
  () => player.isActive && player.station?.stationuuid === station.value.stationuuid,
);

function togglePlay() {
  if (isThisPlaying.value) void player.togglePlay();
  else void player.play(station.value);
}

const place = computed(() =>
  [station.value.state, countryName(station.value.countrycode, station.value.country)]
    .filter((s) => s?.trim())
    .join(", "),
);
const tags = computed(() =>
  [
    ...new Set(
      station.value.tags
        .split(",")
        .map((t) => t.trim().toLowerCase())
        .filter(Boolean),
    ),
  ].slice(0, 8),
);
const homepage = computed(() => {
  const url = station.value.homepage.trim();
  if (!/^https?:\/\//i.test(url)) return null;
  const label = url.replace(/^https?:\/\/(www\.)?/i, "").replace(/\/$/, "");
  return { url, label };
});
const language = computed(
  () => stationLanguages(station.value.language, station.value.languagecodes).join(", ") || t("common.notListed"),
);
const stream = computed(() => {
  const s = station.value;
  return (
    [listedCodec(s.codec), s.bitrate ? t("common.kbps", { n: s.bitrate }) : null].filter(Boolean).join(" · ") ||
    t("station.unknown")
  );
});
const lastCheck = computed(() => {
  const s = station.value;
  if (!s.lastchecktime_iso8601) return { text: t("station.notChecked"), tone: "text-muted" };
  return s.lastcheckok
    ? { text: t("station.online"), tone: "text-live" }
    : { text: t("station.failed"), tone: "text-favorite" };
});
const lastCheckWhen = computed(() => {
  const time = Date.parse(station.value.lastchecktime_iso8601);
  if (Number.isNaN(time)) return "";
  return new Date(time).toLocaleString(locale.value, { dateStyle: "medium", timeStyle: "short" });
});
const streamUrl = computed(() => station.value.url_resolved || station.value.url);

const voted = ref(votedIds.has(props.station.stationuuid));
const voting = ref(false);
const notice = ref<{ text: string; error: boolean } | null>(null);

async function vote() {
  if (voted.value || voting.value) return;
  voting.value = true;
  notice.value = null;
  try {
    const r = await api.voteStation(station.value.stationuuid);
    if (r.ok) {
      voted.value = true;
      votedIds.add(station.value.stationuuid);
      station.value = { ...station.value, votes: station.value.votes + 1 };
      notice.value = { text: t("station.voteCounted"), error: false };
    } else {
      notice.value = {
        text: r.message ? t("station.voteNotCountedReason", { reason: r.message }) : t("station.voteNotCounted"),
        error: true,
      };
    }
  } catch (e) {
    notice.value = { text: errorText(e), error: true };
  } finally {
    voting.value = false;
  }
}

async function copyStream() {
  try {
    await api.copyText(streamUrl.value);
    notice.value = { text: t("station.linkCopied"), error: false };
  } catch (e) {
    notice.value = { text: t("station.copyFailed", { error: String(e) }), error: true };
  }
}

async function openHomepage() {
  if (!homepage.value) return;
  try {
    await api.openUrl(homepage.value.url);
  } catch (e) {
    notice.value = { text: t("station.openFailed", { error: String(e) }), error: true };
  }
}

function showGenre(tag: string) {
  browse.showGenre(tag);
  emit("navigate", "browse");
}
</script>

<template>
  <main class="flex h-full flex-col gap-4 p-5">
    <header class="flex h-11 shrink-0 items-center gap-2">
      <button class="icon-button" :aria-label="t('common.back')" @click="emit('back')">
        <AppIcon name="back" />
      </button>
      <span class="grow text-center text-[17px] font-bold">{{ t("station.title") }}</span>
      <span v-if="custom" class="size-11 shrink-0" aria-hidden="true" />
      <button
        v-else
        class="icon-button"
        :class="isFavorite ? 'text-favorite!' : 'text-muted!'"
        :aria-label="isFavorite ? t('common.removeFromFavorites') : t('common.addToFavorites')"
        :aria-pressed="isFavorite"
        @click="library.toggleFavorite(station)"
      >
        <AppIcon name="heart" :size="20" :filled="isFavorite" />
      </button>
    </header>

    <div class="flex min-h-0 grow flex-col gap-4 scroll-list">
      <div class="flex flex-col items-center gap-1 text-center">
        <div class="mb-2">
          <StationTile
            :name="station.name"
            :favicon="station.favicon"
            :seed="station.stationuuid"
            :size="96"
            :radius="26"
          />
        </div>
        <h1 class="m-0 line-clamp-2 text-2xl font-bold">{{ station.name }}</h1>
        <span v-if="custom" class="text-[13px] text-muted">{{ t("customStation.addedByYou") }}</span>
        <span v-else-if="place" class="text-[13px] text-muted">{{ place }}</span>
      </div>

      <div v-if="tags.length" class="flex flex-wrap justify-center gap-1.5" role="group" :aria-label="t('station.tags')">
        <button
          v-for="tag in tags"
          :key="tag"
          class="flex h-7 items-center rounded-full border border-line px-3 text-xs text-fg"
          :aria-label="t('station.browseTag', { tag })"
          @click="showGenre(tag)"
        >
          {{ tag }}
        </button>
      </div>

      <section
        class="flex shrink-0 flex-col rounded-[20px] border px-4 py-1 text-[13px]"
        :style="{ background: 'var(--ag-surface)', borderColor: 'var(--ag-surface-border)' }"
        :aria-label="t('station.details')"
      >
        <div v-if="!custom" class="flex h-[42px] items-center justify-between gap-4 border-b border-divider">
          <span class="shrink-0 text-muted">{{ t("station.homepage") }}</span>
          <button
            v-if="homepage"
            class="min-w-0 truncate font-semibold text-accent"
            :title="homepage.url"
            @click="openHomepage"
          >
            {{ homepage.label }}
          </button>
          <span v-else class="text-muted">{{ t("common.notListed") }}</span>
        </div>
        <div v-if="!custom" class="flex h-[42px] items-center justify-between gap-4 border-b border-divider">
          <span class="shrink-0 text-muted">{{ t("station.language") }}</span><span class="min-w-0 truncate">{{ language }}</span>
        </div>
        <div class="flex h-[42px] items-center justify-between gap-4 border-b border-divider">
          <span class="shrink-0 text-muted">{{ t("station.stream") }}</span><span class="min-w-0 truncate">{{ stream }}</span>
        </div>
        <div v-if="custom" class="flex h-[42px] items-center justify-between gap-4">
          <span class="shrink-0 text-muted">{{ t("customStation.link") }}</span>
          <span class="min-w-0 truncate" :title="streamUrl">{{ streamUrl }}</span>
        </div>
        <div v-else class="flex h-[42px] items-center justify-between gap-4">
          <span class="shrink-0 text-muted">{{ t("station.lastCheck") }}</span>
          <span class="min-w-0 truncate font-semibold" :class="lastCheck.tone" :title="lastCheckWhen">
            {{ lastCheck.text }}
          </span>
        </div>
      </section>

      <button
        class="flex h-11 shrink-0 items-center justify-center gap-2 rounded-full border text-sm font-semibold"
        :class="isThisPlaying ? 'border-accent bg-accent text-white' : 'border-line text-fg'"
        @click="togglePlay"
      >
        <AppIcon :name="isThisPlaying ? 'pause' : 'play'" :size="16" />
        {{ isThisPlaying ? t("station.pause") : t("common.play") }}
      </button>

      <div class="flex shrink-0 gap-2">
        <button
          v-if="custom"
          class="flex h-11 flex-1 items-center justify-center gap-2 rounded-full border border-line bg-control text-[13px] font-semibold text-fg"
          @click="emit('edit', station)"
        >
          <AppIcon name="pencil" :size="16" />
          {{ t("customStation.edit") }}
        </button>
        <button
          v-else
          class="flex h-11 flex-1 items-center justify-center gap-2 rounded-full border text-[13px] font-semibold transition-colors"
          :class="voted ? 'border-fg bg-fg text-bg' : 'border-line bg-control text-fg'"
          :aria-pressed="voted"
          :disabled="voting"
          @click="vote"
        >
          <AppIcon name="vote" :size="16" />
          {{ voted ? t("station.voted") : t("station.vote") }}
          <span class="font-normal opacity-70">{{ station.votes.toLocaleString(locale) }}</span>
        </button>
        <button
          class="flex h-11 flex-1 items-center justify-center gap-2 rounded-full border border-line bg-control text-[13px] font-semibold text-fg"
          :disabled="!streamUrl"
          @click="copyStream"
        >
          <AppIcon name="copy" :size="16" />
          {{ t("station.copyLink") }}
        </button>
      </div>
      <button
        v-if="custom"
        class="flex h-11 shrink-0 items-center justify-center gap-2 rounded-full border border-line bg-control text-[13px] font-semibold text-danger"
        @click="deleteDialog?.open()"
      >
        <AppIcon name="trash" :size="16" />
        {{ t("customStation.delete") }}
      </button>

      <p
        class="m-0 min-h-4 px-1 text-center text-xs"
        :class="notice?.error ? 'text-favorite' : 'text-muted'"
        aria-live="polite"
      >
        {{ notice?.text }}
      </p>
    </div>

    <NowPlayingBar @open="emit('navigate', 'player')" />
    <DeleteStationDialog v-if="custom" ref="deleteDialog" :station="station" @deleted="emit('back')" />
  </main>
</template>
