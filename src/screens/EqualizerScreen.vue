<script setup lang="ts">
import { computed } from "vue";
import AppIcon from "../components/AppIcon.vue";
import EqSlider from "../components/EqSlider.vue";
import NowPlayingBar from "../components/NowPlayingBar.vue";
import { EQ_BAND_LABELS, EQ_MAX_DB, EQ_PRESETS, type EqGains, matchingPreset } from "../lib/eq";
import { usePlayerStore } from "../stores/player";

const emit = defineEmits<{ navigate: ["player"] }>();
const player = usePlayerStore();

const activePreset = computed(() => matchingPreset(player.eq.gainsDb));

function pickPreset(gainsDb: EqGains) {
  // Picking a preset while the EQ is off turns it on: otherwise the click seems to do nothing.
  player.setEqualizer({ enabled: true, gainsDb });
}

function reset() {
  player.setEqualizer({ ...player.eq, gainsDb: [0, 0, 0, 0, 0] });
}
</script>

<template>
  <main class="flex h-full flex-col gap-4 p-5">
    <header class="flex h-11 items-center gap-2">
      <button class="icon-button" aria-label="Back to player" @click="emit('navigate', 'player')">
        <AppIcon name="back" />
      </button>
      <h1 class="m-0 grow text-center text-[17px] font-bold">Equalizer</h1>
      <button
        class="relative h-11 w-[52px] shrink-0"
        role="switch"
        :aria-checked="player.eq.enabled"
        aria-label="Equalizer on or off"
        @click="player.setEqualizer({ ...player.eq, enabled: !player.eq.enabled })"
      >
        <span
          class="absolute top-[7px] left-0 h-[30px] w-[52px] rounded-full transition-colors"
          :class="player.eq.enabled ? 'bg-accent' : 'bg-line'"
        />
        <span
          class="absolute top-2.5 size-6 rounded-full bg-white shadow-sm transition-[left]"
          :class="player.eq.enabled ? 'left-[25px]' : 'left-[3px]'"
        />
      </button>
    </header>

    <div class="flex flex-wrap gap-2" role="group" aria-label="Presets">
      <button
        v-for="p in EQ_PRESETS"
        :key="p.name"
        class="h-[34px] rounded-full border px-3.5 text-[13px] font-medium transition-colors"
        :class="
          player.eq.enabled && activePreset === p.name
            ? 'border-fg bg-fg text-bg'
            : 'border-line bg-control text-fg'
        "
        :aria-pressed="player.eq.enabled && activePreset === p.name"
        @click="pickPreset(p.gainsDb)"
      >
        {{ p.name }}
      </button>
    </div>

    <section
      class="glass-card flex gap-2 !px-4 transition-opacity"
      :class="player.eq.enabled ? 'opacity-100' : 'opacity-40'"
      aria-label="Bands"
    >
      <div
        class="mt-6 flex h-[200px] w-7 shrink-0 flex-col justify-between text-right text-[11px] text-muted"
        aria-hidden="true"
      >
        <span class="-mt-1.5">+{{ EQ_MAX_DB }}</span><span>0</span><span class="-mb-1.5">−{{ EQ_MAX_DB }}</span>
      </div>
      <div class="flex grow justify-around">
        <EqSlider
          v-for="(label, i) in EQ_BAND_LABELS"
          :key="label"
          :label="label"
          :value="player.eq.gainsDb[i]"
          @change="player.setEqBand(i, $event)"
        />
      </div>
    </section>

    <div class="flex h-10 items-center justify-between px-1">
      <span class="text-[13px] text-muted">
        {{ player.eq.enabled ? "Applies to every station" : "Off: stations play unchanged" }}
      </span>
      <button class="pill-button" @click="reset">Reset</button>
    </div>

    <NowPlayingBar @open="emit('navigate', 'player')" />
  </main>
</template>
