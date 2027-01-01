<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../components/AppIcon.vue";
import NowPlayingBar from "../components/NowPlayingBar.vue";
import TimeField from "../components/TimeField.vue";
import ToggleSwitch from "../components/ToggleSwitch.vue";
import { stopsNextDay } from "../lib/schedule";
import { usePlayerStore } from "../stores/player";
import { useScheduleStore } from "../stores/schedule";
import { useTrayStore } from "../stores/tray";

/** Weekly schedule, reached from Settings: start and stop times for each day. "Close to tray" is
 *  repeated here because closing the window otherwise quits the app, and the schedule with it. */
const emit = defineEmits<{ back: []; navigate: ["player"] }>();

const { t, locale } = useI18n();
const store = useScheduleStore();
const player = usePlayerStore();
const tray = useTrayStore();

/** The day whose times "every day" copies: the last one changed. */
const source = ref(0);

const dayNames = computed(() => {
  const format = new Intl.DateTimeFormat(locale.value, { weekday: "long" });
  return store.schedule.days.map((_, i) => {
    const name = format.format(new Date(2027, 0, 4 + i)); // 4 January 2027 is a Monday.
    return name.charAt(0).toLocaleUpperCase(locale.value) + name.slice(1);
  });
});

const nextText = computed(() => {
  if (!store.next) return null;
  const time = new Intl.DateTimeFormat(locale.value, {
    weekday: "long",
    hour: "2-digit",
    minute: "2-digit",
    hourCycle: "h23",
  }).format(store.next.at);
  return t(store.next.on ? "schedule.nextStart" : "schedule.nextStop", { time });
});

const sameTimes = computed(() => {
  const { start, stop } = store.schedule.days[source.value];
  return store.schedule.days.every((d) => d.start === start && d.stop === stop);
});

function setTime(index: number, changes: { start?: string; stop?: string }) {
  source.value = index;
  store.setDay(index, changes);
}
</script>

<template>
  <main class="flex h-full flex-col gap-4 p-5">
    <header class="flex h-11 shrink-0 items-center gap-2">
      <button class="icon-button" :aria-label="t('common.back')" @click="emit('back')">
        <AppIcon name="back" />
      </button>
      <h1 class="m-0 grow text-center text-[17px] font-bold">{{ t("schedule.title") }}</h1>
      <span class="size-11 shrink-0" />
    </header>

    <div class="flex min-h-0 grow flex-col gap-4 scroll-list">
      <section
        class="flex shrink-0 items-center gap-3 rounded-[20px] border py-1 pr-3 pl-4 text-[13px]"
        :style="{ background: 'var(--ag-surface)', borderColor: 'var(--ag-surface-border)' }"
      >
        <span class="flex min-w-0 grow flex-col gap-0.5 py-2">
          <span class="font-semibold text-fg">{{ t("schedule.enable") }}</span>
          <span class="text-xs text-muted">{{ t("schedule.enableHint") }}</span>
          <span v-if="store.schedule.enabled && !player.station" class="text-xs text-favorite">
            {{ t("schedule.noStation") }}
          </span>
          <span v-else-if="nextText" class="text-xs text-accent">{{ nextText }}</span>
        </span>
        <ToggleSwitch
          :checked="store.schedule.enabled"
          :label="t('schedule.enable')"
          @toggle="store.setEnabled(!store.schedule.enabled)"
        />
      </section>

      <section
        class="flex shrink-0 flex-col rounded-[20px] border py-1 pr-3 pl-4 text-[13px]"
        :style="{ background: 'var(--ag-surface)', borderColor: 'var(--ag-surface-border)' }"
      >
        <p class="m-0 border-b border-divider py-2.5 text-xs text-muted">{{ t("schedule.whileRunning") }}</p>
        <div class="flex items-center gap-3">
          <span class="flex min-w-0 grow flex-col gap-0.5 py-2">
            <span class="font-semibold text-fg">{{ t("settings.closeToTray") }}</span>
            <span class="text-xs text-muted">{{ t("settings.closeToTrayHint") }}</span>
          </span>
          <ToggleSwitch
            :checked="tray.closeToTray"
            :label="t('settings.closeToTray')"
            @toggle="tray.setCloseToTray(!tray.closeToTray)"
          />
        </div>
      </section>

      <section
        class="flex shrink-0 flex-col rounded-[20px] border py-1 pr-3 pl-4 text-[13px]"
        :style="{ background: 'var(--ag-surface)', borderColor: 'var(--ag-surface-border)' }"
      >
        <div
          v-for="(day, i) in store.schedule.days"
          :key="i"
          class="flex min-h-[52px] items-center gap-2 border-b border-divider"
        >
          <span class="flex min-w-0 grow flex-col">
            <span class="truncate font-semibold" :class="day.on ? 'text-fg' : 'text-muted'">{{ dayNames[i] }}</span>
            <span v-if="day.on && stopsNextDay(day)" class="text-[11px] leading-tight text-muted">
              {{ t("schedule.nextDay") }}
            </span>
          </span>
          <TimeField
            :model-value="day.start"
            :label="t('schedule.startTime', { day: dayNames[i] })"
            :disabled="!day.on"
            @update:model-value="setTime(i, { start: $event })"
          />
          <span class="text-muted" aria-hidden="true">–</span>
          <TimeField
            :model-value="day.stop"
            :label="t('schedule.stopTime', { day: dayNames[i] })"
            :disabled="!day.on"
            @update:model-value="setTime(i, { stop: $event })"
          />
          <ToggleSwitch :checked="day.on" :label="dayNames[i]" @toggle="store.setDay(i, { on: !day.on })" />
        </div>
        <button
          class="h-11 text-left font-semibold text-accent disabled:text-muted disabled:opacity-60"
          :disabled="sameTimes"
          @click="store.setAllTimes(store.schedule.days[source])"
        >
          {{ t("schedule.everyDay", store.schedule.days[source]) }}
        </button>
      </section>
    </div>

    <NowPlayingBar @open="emit('navigate', 'player')" />
  </main>
</template>
