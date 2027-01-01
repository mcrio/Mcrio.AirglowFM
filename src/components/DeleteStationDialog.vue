<script setup lang="ts">
import { ref } from "vue";
import { useI18n } from "vue-i18n";
import type { Station } from "../lib/types";
import { useLibraryStore } from "../stores/library";
import { usePlayerStore } from "../stores/player";

/** Asks before deleting a station added by URL: unlike a directory station, it can't be found again. */
const props = defineProps<{ station: Station }>();
const emit = defineEmits<{ deleted: [] }>();
const { t } = useI18n();
const library = useLibraryStore();
const player = usePlayerStore();

const dialog = ref<HTMLDialogElement | null>(null);
defineExpose({ open: () => dialog.value?.showModal() });

function remove() {
  const { stationuuid } = props.station;
  dialog.value?.close();
  library.remove(stationuuid);
  emit("deleted");
  void player.forget(stationuuid);
}
</script>

<template>
  <!-- A native modal: keeps focus inside and closes on Escape. -->
  <dialog
    ref="dialog"
    class="m-auto w-80 rounded-3xl border px-5 pt-6 pb-5 text-center text-fg backdrop:bg-(--ag-scrim)"
    :style="{
      background: 'var(--ag-dialog)',
      borderColor: 'var(--ag-surface-border)',
      boxShadow: 'var(--ag-dialog-shadow)',
    }"
    aria-labelledby="delete-station-title"
  >
    <h2 id="delete-station-title" class="m-0 line-clamp-3 text-[17px] font-bold wrap-anywhere">
      {{ t("customStation.deleteTitle", { name: station.name }) }}
    </h2>
    <p class="mt-2 mb-5 text-[13px] leading-normal text-muted">{{ t("customStation.deleteText") }}</p>
    <div class="flex gap-2">
      <button
        class="h-11 min-w-0 flex-1 truncate rounded-full border border-line bg-control px-3 text-[13px] font-semibold text-fg"
        @click="dialog?.close()"
      >
        {{ t("common.cancel") }}
      </button>
      <button
        class="h-11 min-w-0 flex-1 truncate rounded-full bg-danger px-3 text-[13px] font-semibold text-danger-fg"
        @click="remove"
      >
        {{ t("customStation.delete") }}
      </button>
    </div>
  </dialog>
</template>
