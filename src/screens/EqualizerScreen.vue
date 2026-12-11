<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../components/AppIcon.vue";
import EqSlider from "../components/EqSlider.vue";
import NowPlayingBar from "../components/NowPlayingBar.vue";
import ToggleSwitch from "../components/ToggleSwitch.vue";
import { EQ_BANDS_HZ, EQ_MAX_DB, EQ_PRESETS, type EqGains, formatHz, matchingPreset } from "../lib/eq";
import { usePlayerStore } from "../stores/player";

const emit = defineEmits<{ navigate: ["player"] }>();
const player = usePlayerStore();
const { t, locale } = useI18n();

const bandLabels = computed(() => EQ_BANDS_HZ.map((hz) => formatHz(hz, locale.value)));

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
    <header class="flex h-11 shrink-0 items-center gap-2">
      <button class="icon-button" :aria-label="t('common.backToPlayer')" @click="emit('navigate', 'player')">
        <AppIcon name="back" />
      </button>
      <h1 class="m-0 grow text-center text-[17px] font-bold">{{ t("equalizer.title") }}</h1>
      <ToggleSwitch
        :checked="player.eq.enabled"
        :label="t('equalizer.onOff')"
        @toggle="player.setEqualizer({ ...player.eq, enabled: !player.eq.enabled })"
      />
    </header>

    <div class="-mx-5 flex min-h-0 grow flex-col gap-4 overflow-y-auto px-5">
      <div class="flex shrink-0 flex-wrap gap-2" role="group" :aria-label="t('equalizer.presets')">
        <button
          v-for="p in EQ_PRESETS"
          :key="p.id"
          class="chip"
          :class="{ 'chip-on': player.eq.enabled && activePreset === p.id }"
          :aria-pressed="player.eq.enabled && activePreset === p.id"
          @click="pickPreset(p.gainsDb)"
        >
          {{ t(`equalizer.preset.${p.id}`) }}
        </button>
      </div>

      <section
        class="glass-card flex shrink-0 gap-2 !px-4 transition-opacity"
        :class="player.eq.enabled ? 'opacity-100' : 'opacity-40'"
        :aria-label="t('equalizer.bands')"
      >
        <div
          class="mt-6 flex h-[200px] w-7 shrink-0 flex-col justify-between text-right text-[11px] text-muted"
          aria-hidden="true"
        >
          <span class="-mt-1.5">+{{ EQ_MAX_DB }}</span><span>0</span><span class="-mb-1.5">−{{ EQ_MAX_DB }}</span>
        </div>
        <div class="flex grow justify-around">
          <EqSlider
            v-for="(label, i) in bandLabels"
            :key="i"
            :label="label"
            :value="player.eq.gainsDb[i]"
            @change="player.setEqBand(i, $event)"
          />
        </div>
      </section>

      <div class="flex h-10 shrink-0 items-center justify-between px-1">
        <span class="text-[13px] text-muted">
          {{ player.eq.enabled ? t("equalizer.appliesToAll") : t("equalizer.off") }}
        </span>
        <button class="pill-button" @click="reset">{{ t("equalizer.reset") }}</button>
      </div>
    </div>

    <NowPlayingBar @open="emit('navigate', 'player')" />
  </main>
</template>
