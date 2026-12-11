<script setup lang="ts">
/**
 * One vertical EQ band, drawn as in the design (track, centre line, fill from 0 dB, knob).
 * Drag anywhere on the column, use the arrow keys, or double-click to reset the band to 0 dB.
 */
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import { EQ_MAX_DB, formatGain } from "../lib/eq";

const props = defineProps<{ value: number; label: string }>();
const emit = defineEmits<{ change: [db: number] }>();
const { t } = useI18n();

const TRACK_PX = 200;
const track = ref<HTMLElement | null>(null);
const dragging = ref(false);

/** 0 at the bottom (−12 dB) to 1 at the top (+12 dB). */
const position = computed(() => (props.value + EQ_MAX_DB) / (2 * EQ_MAX_DB));
const fill = computed(() => {
  const pos = position.value * TRACK_PX;
  const half = TRACK_PX / 2;
  return props.value >= 0 ? { bottom: `${half}px`, height: `${pos - half}px` } : { bottom: `${pos}px`, height: `${half - pos}px` };
});

function valueAt(clientY: number): number {
  const rect = track.value!.getBoundingClientRect();
  const ratio = 1 - (clientY - rect.top) / rect.height;
  return ratio * 2 * EQ_MAX_DB - EQ_MAX_DB;
}

function onPointerDown(e: PointerEvent) {
  if (e.button !== 0) return;
  (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  (e.currentTarget as HTMLElement).focus();
  dragging.value = true;
  emit("change", valueAt(e.clientY));
}

function onPointerMove(e: PointerEvent) {
  if (dragging.value) emit("change", valueAt(e.clientY));
}

function onPointerUp() {
  dragging.value = false;
}

function onKeyDown(e: KeyboardEvent) {
  const steps: Record<string, number> = { ArrowUp: 1, ArrowRight: 1, ArrowDown: -1, ArrowLeft: -1, PageUp: 3, PageDown: -3 };
  if (e.key in steps) emit("change", props.value + steps[e.key]);
  else if (e.key === "Home") emit("change", EQ_MAX_DB);
  else if (e.key === "End") emit("change", -EQ_MAX_DB);
  else if (e.key === "0" || e.key === "Delete" || e.key === "Backspace") emit("change", 0);
  else return;
  e.preventDefault();
}
</script>

<template>
  <div class="flex w-12 flex-col items-center gap-2">
    <span class="h-4 text-xs leading-4 font-semibold whitespace-nowrap tabular-nums">{{ formatGain(value) }}</span>
    <div
      class="eq-slider flex w-12 cursor-ns-resize touch-none justify-center rounded-full outline-none"
      :class="{ 'is-dragging': dragging }"
      role="slider"
      tabindex="0"
      aria-orientation="vertical"
      :aria-label="t('equalizer.band', { label })"
      :aria-valuemin="-EQ_MAX_DB"
      :aria-valuemax="EQ_MAX_DB"
      :aria-valuenow="value"
      :aria-valuetext="formatGain(value)"
      @pointerdown="onPointerDown"
      @pointermove="onPointerMove"
      @pointerup="onPointerUp"
      @pointercancel="onPointerUp"
      @lostpointercapture="onPointerUp"
      @keydown="onKeyDown"
      @dblclick="emit('change', 0)"
    >
      <div ref="track" class="relative w-1.5 rounded-full bg-line" :style="{ height: `${TRACK_PX}px` }">
        <div class="absolute top-[99px] -right-[5px] -left-[5px] h-0.5 bg-line" />
        <div class="eq-fill absolute inset-x-0 rounded-full" :style="fill" />
        <div class="eq-knob absolute -left-[7px] size-5 rounded-full" :style="{ bottom: `${position * TRACK_PX - 10}px` }" />
      </div>
    </div>
    <span class="h-4 text-[11px] leading-4 whitespace-nowrap text-muted">{{ label }}</span>
  </div>
</template>

<style scoped>
.eq-fill {
  background: linear-gradient(0deg, var(--ag-accent), var(--ag-live));
}
.eq-knob {
  background: var(--ag-fg);
  box-shadow: 0 0 0 4px var(--ag-glow-1);
  transition: box-shadow 120ms;
}
.eq-slider:focus-visible .eq-knob,
.eq-slider.is-dragging .eq-knob {
  box-shadow: 0 0 0 6px var(--ag-glow-1);
}
.eq-slider:focus-visible {
  outline: none;
}
.eq-slider:focus-visible .eq-knob {
  outline: 2px solid var(--ag-accent);
  outline-offset: 2px;
}
</style>
