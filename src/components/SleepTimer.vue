<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import { usePlayerStore } from "../stores/player";
import { useSleepStore } from "../stores/sleep";
import AppIcon from "./AppIcon.vue";

/** The moon button in the player's top row and its menu. While the timer runs, the moon glows and the
 *  minutes left slide out to its left, so the button widens and the moon stays in place. */
const CHOICES = [15, 30, 45, 60, 90];

const sleep = useSleepStore();
const player = usePlayerStore();
const { t, locale } = useI18n();

const button = ref<HTMLButtonElement | null>(null);
const menu = ref<HTMLDialogElement | null>(null);
/** Where the menu opens: under the button, right edges lined up. */
const position = ref({ top: "0px", right: "0px" });

const running = computed(() => sleep.minutesLeft !== null);
const number = computed(() => new Intl.NumberFormat(locale.value));
const duration = computed(
  () => new Intl.NumberFormat(locale.value, { style: "unit", unit: "minute", unitDisplay: "long" }),
);
const label = computed(() =>
  sleep.minutesLeft === null
    ? t("sleepTimer.title")
    : t("sleepTimer.running", { time: duration.value.format(sleep.minutesLeft) }),
);
const items = computed(() => [
  ...CHOICES.map((minutes) => ({ minutes, text: duration.value.format(minutes) })),
  { minutes: null, text: t("sleepTimer.off") },
]);

function openMenu() {
  const { bottom, right } = button.value!.getBoundingClientRect();
  position.value = { top: `${bottom + 4}px`, right: `${window.innerWidth - right}px` };
  menu.value?.showModal();
}

/** The dialog gives the focus back to the button, and the webview then outlines it. After a mouse click
 *  that only distracts, so the focus goes; keyboard users (detail is 0) keep their place. */
function close(e: MouseEvent) {
  menu.value?.close();
  if (e.detail > 0) button.value?.blur();
}

function pick(minutes: number | null, e: MouseEvent) {
  // The radio may have stopped while the menu was open.
  if (minutes === null || player.isActive) sleep.set(minutes);
  close(e);
}
</script>

<template>
  <!-- Nothing to stop while the radio is off. After an error a running timer can still be turned off. -->
  <button
    ref="button"
    class="icon-button w-auto px-3 disabled:cursor-default disabled:opacity-40"
    :class="running ? 'text-accent' : ''"
    :disabled="!player.isActive && !running"
    :aria-label="label"
    aria-haspopup="dialog"
    @click="openMenu"
  >
    <Transition name="countdown">
      <span v-if="sleep.minutesLeft !== null" class="countdown text-[13px] font-semibold tabular-nums">
        {{ number.format(sleep.minutesLeft) }}
      </span>
    </Transition>
    <AppIcon name="moon" :filled="running" class="moon" :class="{ glow: running, fading: sleep.fading }" />
  </button>
  <!-- A native modal: keeps focus inside, closes on Escape. The dialog itself has no padding, so a
       click that lands on it came from outside the menu. -->
  <dialog
    ref="menu"
    class="fixed bottom-auto left-auto m-0 w-max min-w-44 rounded-2xl border p-0 backdrop:bg-transparent"
    :style="{
      ...position,
      background: 'var(--ag-dialog)',
      borderColor: 'var(--ag-surface-border)',
      boxShadow: 'var(--ag-dialog-shadow)',
    }"
    aria-labelledby="sleep-timer-title"
    @click.self="close"
  >
    <div class="flex flex-col p-1.5">
      <h2 id="sleep-timer-title" class="m-0 px-3 pt-1.5 pb-1 text-xs font-semibold text-muted">
        {{ t("sleepTimer.title") }}
      </h2>
      <button
        v-for="i in items"
        :key="i.minutes ?? 'off'"
        class="flex h-11 items-center gap-3 rounded-xl px-3 text-left text-[14px] text-fg transition-colors hover:bg-control"
        :class="sleep.picked === i.minutes ? 'font-semibold' : ''"
        :aria-pressed="sleep.picked === i.minutes"
        @click="pick(i.minutes, $event)"
      >
        <span class="grow">{{ i.text }}</span>
        <AppIcon v-if="sleep.picked === i.minutes" name="check" :size="16" class="text-accent" />
      </button>
    </div>
  </dialog>
</template>

<style scoped>
/* Wide enough for two digits; the content is right-aligned, so it slides out from behind the moon. */
.countdown {
  display: flex;
  justify-content: flex-end;
  width: 24px;
  padding-right: 5px;
  overflow: hidden;
}
.countdown-enter-active,
.countdown-leave-active {
  transition:
    width 0.25s ease-out,
    padding 0.25s ease-out,
    opacity 0.25s ease-out;
}
.countdown-enter-from,
.countdown-leave-to {
  width: 0;
  padding-right: 0;
  opacity: 0;
}
.moon {
  flex-shrink: 0;
  filter: drop-shadow(0 0 0 transparent) drop-shadow(0 0 0 transparent);
  transition:
    color 0.25s ease-out,
    fill 0.25s ease-out,
    filter 0.25s ease-out,
    opacity 0.25s ease-out;
}
.glow {
  filter: drop-shadow(0 0 4px var(--ag-accent)) drop-shadow(0 0 9px var(--ag-accent));
}
/* Dims along with the music, over the same 30 s as the backend's fade (audio/sleep.rs). */
.fading {
  filter: drop-shadow(0 0 0 transparent) drop-shadow(0 0 0 transparent);
  opacity: 0.4;
  transition-duration: 30s;
  transition-timing-function: linear;
}
@media (prefers-reduced-motion: reduce) {
  .countdown-enter-active,
  .countdown-leave-active,
  .moon:not(.fading) {
    transition: none;
  }
}
</style>
