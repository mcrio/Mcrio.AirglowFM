<script setup lang="ts">
/**
 * Compact title bar in the Glow style, used where the window has no native decorations
 * (Linux: GTK3 draws its own tall client-side header on Wayland, which KDE can't replace,
 * so `tauri.linux.conf.json` turns decorations off). Windows and macOS keep native bars.
 */
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useI18n } from "vue-i18n";

const { t } = useI18n();

const win = getCurrentWindow();

function startDrag(e: MouseEvent) {
  // Left button on the bar itself, not on a control.
  if (e.button !== 0 || (e.target as HTMLElement).closest("button")) return;
  void win.startDragging();
}
</script>

<template>
  <header
    class="relative flex h-8 shrink-0 cursor-default items-center justify-end gap-1 border-b border-divider px-2"
    @mousedown="startDrag"
  >
    <span
      class="pointer-events-none absolute inset-x-0 text-center text-xs font-semibold tracking-[0.02em] text-muted"
    >
      Airglow FM
    </span>
    <button
      class="relative flex h-6 w-7 items-center justify-center rounded-full text-muted hover:bg-control hover:text-fg"
      :aria-label="t('titleBar.minimize')"
      :title="t('titleBar.minimize')"
      @click="win.minimize()"
    >
      <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
        <path d="M2.5 6h7" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
      </svg>
    </button>
    <button
      class="relative flex h-6 w-7 items-center justify-center rounded-full text-muted hover:bg-favorite hover:text-white"
      :aria-label="t('titleBar.close')"
      :title="t('titleBar.close')"
      @click="win.close()"
    >
      <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
        <path d="m3 3 6 6M9 3 3 9" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
      </svg>
    </button>
  </header>
</template>
