<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { initials, tileGradient } from "../lib/station";

/** Station logo from Radio Browser, falling back to colored initials. */
const props = defineProps<{ name: string; favicon?: string; seed: string; size: number; radius: number }>();

const failed = ref(false);
watch(
  () => props.favicon,
  () => (failed.value = false),
);
const showLogo = computed(() => !!props.favicon && /^https?:\/\//.test(props.favicon) && !failed.value);
</script>

<template>
  <div
    class="flex shrink-0 items-center justify-center overflow-hidden font-bold text-white"
    :style="{
      width: `${size}px`,
      height: `${size}px`,
      borderRadius: `${radius}px`,
      background: showLogo ? '#ffffff' : tileGradient(seed),
      fontSize: `${Math.round(size * 0.31)}px`,
    }"
  >
    <img
      v-if="showLogo"
      :src="favicon"
      alt=""
      class="size-full object-contain"
      referrerpolicy="no-referrer"
      @error="failed = true"
    />
    <span v-else aria-hidden="true">{{ initials(name) }}</span>
  </div>
</template>
