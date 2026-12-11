<script setup lang="ts">
/** On/off switch as drawn in the design (52 × 30 track inside a 44 px tall hit area). */
defineProps<{ checked: boolean; label: string }>();
defineEmits<{ toggle: [] }>();
</script>

<template>
  <button
    class="relative h-11 w-[52px] shrink-0"
    role="switch"
    :aria-checked="checked"
    :aria-label="label"
    @click="$emit('toggle')"
  >
    <span
      class="absolute top-[7px] left-0 h-[30px] w-[52px] rounded-full transition-colors"
      :class="checked ? 'bg-accent' : 'bg-line'"
    />
    <span
      class="absolute top-2.5 size-6 rounded-full bg-white shadow-sm transition-[left]"
      :class="checked ? 'left-[25px]' : 'left-[3px]'"
    />
  </button>
</template>
