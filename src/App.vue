<script setup lang="ts">
import { onMounted, ref } from "vue";
import AboutScreen from "./screens/AboutScreen.vue";
import AddStationScreen from "./screens/AddStationScreen.vue";
import BrowseScreen from "./screens/BrowseScreen.vue";
import EqualizerScreen from "./screens/EqualizerScreen.vue";
import FiltersScreen from "./screens/FiltersScreen.vue";
import HistoryScreen from "./screens/HistoryScreen.vue";
import LanguageScreen from "./screens/LanguageScreen.vue";
import LicensesScreen from "./screens/LicensesScreen.vue";
import PlayerScreen from "./screens/PlayerScreen.vue";
import SettingsScreen from "./screens/SettingsScreen.vue";
import ScheduleScreen from "./screens/ScheduleScreen.vue";
import StationScreen from "./screens/StationScreen.vue";
import TitleBar from "./components/TitleBar.vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { Station } from "./lib/types";
import { useBrowseStore } from "./stores/browse";
import { useHistoryStore } from "./stores/history";
import { useLibraryStore } from "./stores/library";
import { usePlayerStore } from "./stores/player";
import { useMediaControlsStore } from "./stores/mediaControls";
import { useScheduleStore } from "./stores/schedule";
import { useSleepStore } from "./stores/sleep";
import { useStartupStore } from "./stores/startup";
import { useTrayStore } from "./stores/tray";

/** The design's five screens plus Add station, Song history, Settings, Weekly schedule, Language, About and Licenses, in a 400-wide window: a plain
 *  switch, no router. Browse is kept alive so its results and scroll position survive a trip to
 *  Filters or Station details. */
type Screen =
  | "player"
  | "browse"
  | "filters"
  | "equalizer"
  | "station"
  | "addStation"
  | "history"
  | "settings"
  | "schedule"
  | "language"
  | "about"
  | "licenses";
const screen = ref<Screen>("player");
/** Our own title bar where the window has no native one (Linux, see TitleBar.vue). */
const customTitleBar = ref(false);
/** Station shown in Station details, and the screen its back button returns to. */
const detail = ref<Station | null>(null);
const detailFrom = ref<Screen>("player");
/** What Add station opens with: a station to edit, a link from the search box, or nothing. */
const adding = ref<{ station?: Station; link?: string; from: Screen }>({ from: "player" });

const library = useLibraryStore();
const player = usePlayerStore();
const browse = useBrowseStore();

onMounted(async () => {
  customTitleBar.value = !(await getCurrentWindow().isDecorated());
  await Promise.all([library.load(), browse.load(), useHistoryStore().init()]);
  await player.init();
  await Promise.all([useTrayStore().init(), useMediaControlsStore().init(), useSleepStore().init()]);
  // The schedule first: while it is on, it decides whether a launch at startup plays.
  await useScheduleStore().init();
  await useStartupStore().init();
});

function navigate(to: Screen) {
  if (to === "station") {
    // From the player: details of the current station.
    if (!player.station) return;
    openStation(player.station);
    return;
  }
  screen.value = to;
}

function openStation(s: Station) {
  detail.value = s;
  if (screen.value !== "station") detailFrom.value = screen.value;
  screen.value = "station";
}

function addStation(link?: string) {
  adding.value = { link, from: screen.value };
  screen.value = "addStation";
}

function editStation(s: Station) {
  adding.value = { station: s, from: "station" };
  screen.value = "addStation";
}

/** A new station shows up in the player's favorites; an edited one in its details. */
function stationSaved(s: Station) {
  if (adding.value.station) {
    detail.value = s;
    screen.value = "station";
  } else {
    library.playerList = "favorites";
    screen.value = "player";
  }
}
</script>

<template>
  <!-- Without native decorations there is no window border or shadow, so draw a hairline. -->
  <div class="relative flex h-full flex-col" :class="customTitleBar ? 'ring-1 ring-line ring-inset' : ''">
    <!-- Tauri resizes an undecorated window from a 5 px border but shows no cursor there; these
         strips only add the cursor. The width is fixed, so just the top and bottom edges. -->
    <template v-if="customTitleBar">
      <div class="absolute inset-x-0 top-0 z-50 h-[5px] cursor-ns-resize" aria-hidden="true" />
      <div class="absolute inset-x-0 bottom-0 z-50 h-[5px] cursor-ns-resize" aria-hidden="true" />
    </template>
    <TitleBar v-if="customTitleBar" />
    <div class="min-h-0 grow">
      <KeepAlive include="BrowseScreen">
        <BrowseScreen v-if="screen === 'browse'" @navigate="navigate" @open="openStation" @add="addStation" />
        <FiltersScreen v-else-if="screen === 'filters'" @navigate="navigate" />
        <EqualizerScreen v-else-if="screen === 'equalizer'" @back="screen = 'settings'" @navigate="navigate" />
        <HistoryScreen v-else-if="screen === 'history'" @back="screen = 'player'" @navigate="navigate" />
        <SettingsScreen v-else-if="screen === 'settings'" @back="screen = 'player'" @navigate="navigate" />
        <ScheduleScreen v-else-if="screen === 'schedule'" @back="screen = 'settings'" @navigate="navigate" />
        <LanguageScreen v-else-if="screen === 'language'" @back="screen = 'settings'" @navigate="navigate" />
        <StationScreen
          v-else-if="screen === 'station' && detail"
          :key="detail.stationuuid"
          :station="detail"
          @back="screen = detailFrom"
          @navigate="navigate"
          @edit="editStation"
        />
        <AddStationScreen
          v-else-if="screen === 'addStation'"
          :station="adding.station"
          :link="adding.link"
          @back="screen = adding.from"
          @navigate="navigate"
          @saved="stationSaved"
        />
        <AboutScreen v-else-if="screen === 'about'" @back="screen = 'settings'" @navigate="navigate" />
        <LicensesScreen v-else-if="screen === 'licenses'" @back="screen = 'about'" />
        <PlayerScreen v-else @navigate="navigate" @open="openStation" @add="addStation()" />
      </KeepAlive>
    </div>
  </div>
</template>
