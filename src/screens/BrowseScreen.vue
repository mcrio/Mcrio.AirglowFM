<script setup lang="ts">
// First cut: search by name. Genre/country/language browsing and filters come next
// (see the design canvas: Browse and Filters screens).
import { onMounted, ref } from "vue";
import AppIcon from "../components/AppIcon.vue";
import StationRow from "../components/StationRow.vue";
import { api } from "../lib/api";
import type { Station } from "../lib/types";
import { usePlayerStore } from "../stores/player";

const emit = defineEmits<{ navigate: ["player"] }>();
const player = usePlayerStore();

const query = ref("");
const results = ref<Station[]>([]);
const loading = ref(false);
const error = ref<string | null>(null);
let timer: ReturnType<typeof setTimeout> | undefined;
let requestId = 0;

async function search() {
  const id = ++requestId;
  loading.value = true;
  error.value = null;
  try {
    const stations = await api.searchStations({ name: query.value.trim() || undefined, order: "popular" });
    if (id === requestId) results.value = stations;
  } catch (e) {
    if (id === requestId) error.value = String(e);
  } finally {
    if (id === requestId) loading.value = false;
  }
}

function onInput() {
  clearTimeout(timer);
  timer = setTimeout(search, 300);
}

// Stay on Browse so the user can sample several stations in a row.
function play(s: Station) {
  void player.play(s);
}

onMounted(search);
</script>

<template>
  <main class="flex h-full flex-col gap-4 p-5">
    <header class="flex h-11 items-center gap-2">
      <button class="icon-button" aria-label="Back to player" @click="emit('navigate', 'player')">
        <AppIcon name="back" />
      </button>
      <label
        class="flex h-11 grow items-center gap-2 rounded-full border border-line bg-control px-4 text-muted focus-within:border-accent"
      >
        <AppIcon name="search" :size="16" />
        <span class="sr-only">Search stations by name</span>
        <input
          v-model="query"
          class="min-w-0 grow bg-transparent text-sm text-fg outline-none placeholder:text-muted"
          placeholder="Search stations"
          autofocus
          @input="onInput"
          @keydown.enter="search"
        />
      </label>
    </header>

    <h2 class="m-0 px-1 text-[17px] font-bold">{{ query.trim() ? "Results" : "Popular" }}</h2>

    <div class="-mt-1.5 flex min-h-0 grow flex-col gap-1 overflow-y-auto" :aria-busy="loading">
      <p v-if="error" class="px-1 text-[13px] text-favorite">{{ error }}</p>
      <p v-else-if="loading && results.length === 0" class="px-1 text-[13px] text-muted">Loading…</p>
      <p v-else-if="!loading && results.length === 0" class="px-1 text-[13px] text-muted">No stations found.</p>
      <StationRow
        v-for="s in results"
        :key="s.stationuuid"
        :station="s"
        :playing="player.station?.stationuuid === s.stationuuid && player.isActive"
        @play="play"
      />
    </div>
  </main>
</template>
