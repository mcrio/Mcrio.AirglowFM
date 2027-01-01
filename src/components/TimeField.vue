<script setup lang="ts">
import { ref, watch } from "vue";
import { parseTime, shiftTime } from "../lib/schedule";

/** A 24-hour time typed as text ("8", "8:30", "17.30"): WebKitGTK has no `<input type="time">`.
 *  Up and Down move it by 15 minutes; anything that isn't a time reverts. */
const props = defineProps<{ modelValue: string; label: string; disabled?: boolean }>();
const emit = defineEmits<{ "update:modelValue": [string] }>();

const text = ref(props.modelValue);
watch(
  () => props.modelValue,
  (v) => (text.value = v),
);

function commit(time = parseTime(text.value)) {
  text.value = time ?? props.modelValue;
  if (time && time !== props.modelValue) emit("update:modelValue", time);
}

function step(minutes: number) {
  commit(shiftTime(parseTime(text.value) ?? props.modelValue, minutes));
}
</script>

<template>
  <input
    v-model="text"
    type="text"
    maxlength="8"
    autocomplete="off"
    spellcheck="false"
    class="h-11 w-[58px] shrink-0 rounded-xl border border-line bg-control text-center text-[13px] text-fg tabular-nums disabled:opacity-40"
    :aria-label="label"
    :disabled="disabled"
    @focus="($event.target as HTMLInputElement).select()"
    @blur="commit()"
    @keydown.enter="commit()"
    @keydown.up.prevent="step(15)"
    @keydown.down.prevent="step(-15)"
  />
</template>
