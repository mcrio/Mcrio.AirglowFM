<script setup lang="ts">
/** Decorative wave around the play button; gently animates while playing. */
defineProps<{ active: boolean }>();

const bars = Array.from({ length: 40 }, (_, i) => {
  const h = 10 + Math.round(Math.abs(Math.sin(i * 0.7) * 26 + Math.sin(i * 1.9) * 14));
  const gap = i >= 15 && i <= 24;
  return { h: gap ? 6 : h, gap, left: i < 15, delay: `${(i % 7) * 0.13}s` };
});
</script>

<template>
  <div class="flex h-[72px] items-center justify-between" aria-hidden="true">
    <span
      v-for="(b, i) in bars"
      :key="i"
      class="w-[3px] origin-center rounded-[2px]"
      :class="active && !b.gap ? 'wave-bar' : ''"
      :style="{
        height: `${b.h}px`,
        background: b.gap ? 'transparent' : b.left ? 'var(--ag-wave-1)' : 'var(--ag-wave-2)',
        animationDelay: b.delay,
      }"
    />
  </div>
</template>

<style scoped>
.wave-bar {
  animation: wave 1.1s ease-in-out infinite alternate;
}
@keyframes wave {
  from {
    transform: scaleY(0.55);
  }
  to {
    transform: scaleY(1);
  }
}
@media (prefers-reduced-motion: reduce) {
  .wave-bar {
    animation: none;
  }
}
</style>
