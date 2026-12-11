<script setup lang="ts">
import { onMounted, ref } from "vue";
import AboutScreen from "./screens/AboutScreen.vue";
import BrowseScreen from "./screens/BrowseScreen.vue";
import EqualizerScreen from "./screens/EqualizerScreen.vue";
import FiltersScreen from "./screens/FiltersScreen.vue";
import LicensesScreen from "./screens/LicensesScreen.vue";
import PlayerScreen from "./screens/PlayerScreen.vue";
import StationScreen from "./screens/StationScreen.vue";
import type { Station } from "./lib/types";
import { useBrowseStore } from "./stores/browse";
import { useLibraryStore } from "./stores/library";
import { usePlayerStore } from "./stores/player";
import { useThemeStore } from "./stores/theme";

/** The design's five screens plus About and Licenses, in a fixed 400×720 window: a plain switch,
 *  no router. Browse is kept alive so its results and scroll position survive a trip to Filters or
 *  Station details. */
type Screen = "player" | "browse" | "filters" | "equalizer" | "station" | "about" | "licenses";
const screen = ref<Screen>("player");
/** Station shown in Station details, and the screen its back button returns to. */
const detail = ref<Station | null>(null);
const detailFrom = ref<Screen>("player");

const theme = useThemeStore();
const library = useLibraryStore();
const player = usePlayerStore();
const browse = useBrowseStore();

onMounted(async () => {
  await Promise.all([theme.load(), library.load(), browse.load()]);
  await player.init();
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
</script>

<template>
  <KeepAlive include="BrowseScreen">
    <BrowseScreen v-if="screen === 'browse'" @navigate="navigate" @open="openStation" />
    <FiltersScreen v-else-if="screen === 'filters'" @navigate="navigate" />
    <EqualizerScreen v-else-if="screen === 'equalizer'" @navigate="navigate" />
    <StationScreen
      v-else-if="screen === 'station' && detail"
      :key="detail.stationuuid"
      :station="detail"
      @back="screen = detailFrom"
      @navigate="navigate"
    />
    <AboutScreen v-else-if="screen === 'about'" @back="screen = 'player'" @navigate="navigate" />
    <LicensesScreen v-else-if="screen === 'licenses'" @back="screen = 'about'" />
    <PlayerScreen v-else @navigate="navigate" @open="openStation" />
  </KeepAlive>
</template>
