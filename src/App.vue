<script setup lang="ts">
import { onMounted, ref } from "vue";
import BrowseScreen from "./screens/BrowseScreen.vue";
import EqualizerScreen from "./screens/EqualizerScreen.vue";
import PlayerScreen from "./screens/PlayerScreen.vue";
import { useLibraryStore } from "./stores/library";
import { usePlayerStore } from "./stores/player";
import { useThemeStore } from "./stores/theme";

/** Five screens in a fixed 400×720 window: a plain switch, no router. Filters and Station details
 *  are next; until then they fall back to the player. */
type Screen = "player" | "browse" | "equalizer" | "station";
const screen = ref<Screen>("player");

const theme = useThemeStore();
const library = useLibraryStore();
const player = usePlayerStore();

onMounted(async () => {
  await Promise.all([theme.load(), library.load()]);
  await player.init();
});

function navigate(to: Screen) {
  screen.value = to === "browse" || to === "equalizer" ? to : "player";
}
</script>

<template>
  <BrowseScreen v-if="screen === 'browse'" @navigate="navigate" />
  <EqualizerScreen v-else-if="screen === 'equalizer'" @navigate="navigate" />
  <PlayerScreen v-else @navigate="navigate" />
</template>
