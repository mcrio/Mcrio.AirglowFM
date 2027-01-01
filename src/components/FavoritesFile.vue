<script lang="ts">
import { ref } from "vue";

/** A file dialog is open. Shared, so leaving Settings and coming back can't open a second one. */
const busy = ref(false);
</script>

<script setup lang="ts">
import { useI18n } from "vue-i18n";
import { api } from "../lib/api";
import { errorText } from "../lib/errors";
import { useLibraryStore } from "../stores/library";
import AppIcon from "./AppIcon.vue";

/** Settings, Favorites: export them to a file, or add the stations of such a file to them. */
const { t } = useI18n();
const library = useLibraryStore();

const message = ref("");
const failed = ref(false);

async function run(action: () => Promise<string>) {
  if (busy.value) return;
  busy.value = true;
  message.value = "";
  failed.value = false;
  try {
    message.value = await action();
  } catch (e) {
    failed.value = true;
    message.value = errorText(e);
  } finally {
    busy.value = false;
  }
}

function exportFile() {
  return run(async () => {
    const now = new Date();
    const date = [now.getFullYear(), now.getMonth() + 1, now.getDate()].map((n) => String(n).padStart(2, "0")).join("-");
    const stations = library.favorites;
    const saved = await api.exportFavorites(stations, `airglow-fm-favorites-${date}.json`, {
      title: t("settings.exportFavorites"),
      fileType: t("settings.favoritesFile"),
    });
    return saved ? t("settings.favoritesExported", { n: stations.length }) : "";
  });
}

function importFile() {
  return run(async () => {
    const stations = await api.importFavorites({
      title: t("settings.importFavorites"),
      fileType: t("settings.favoritesFile"),
    });
    if (!stations) return "";
    const total = new Set(stations.map((s) => s.stationuuid)).size;
    const added = library.addFavorites(stations);
    return t("settings.favoritesImported", { added, existing: total - added });
  });
}
</script>

<template>
  <section class="flex shrink-0 flex-col gap-2.5" aria-labelledby="settings-favorites">
    <h2 id="settings-favorites" class="m-0 text-[13px] font-semibold tracking-[0.04em] text-muted uppercase">
      {{ t("player.favorites") }}
    </h2>
    <div
      class="flex flex-col rounded-[20px] border px-4 py-1 text-[13px]"
      :style="{ background: 'var(--ag-surface)', borderColor: 'var(--ag-surface-border)' }"
    >
      <button
        class="flex min-h-12 items-center gap-3 border-b border-divider py-2 text-left text-fg disabled:opacity-50"
        :disabled="busy || !library.favorites.length"
        @click="exportFile"
      >
        <AppIcon name="export" :size="18" class="shrink-0 text-muted" />
        <span class="flex min-w-0 grow flex-col gap-0.5">
          <span class="font-semibold">{{ t("settings.exportFavorites") }}</span>
          <span class="text-xs text-muted">{{ t("settings.exportFavoritesHint") }}</span>
        </span>
      </button>
      <button
        class="flex min-h-12 items-center gap-3 py-2 text-left text-fg disabled:opacity-50"
        :disabled="busy"
        @click="importFile"
      >
        <AppIcon name="import" :size="18" class="shrink-0 text-muted" />
        <span class="flex min-w-0 grow flex-col gap-0.5">
          <span class="font-semibold">{{ t("settings.importFavorites") }}</span>
          <span class="text-xs text-muted">{{ t("settings.importFavoritesHint") }}</span>
        </span>
      </button>
    </div>
    <p v-if="message" class="m-0 px-4 text-xs text-fg wrap-anywhere" :role="failed ? 'alert' : 'status'">
      {{ message }}
    </p>
  </section>
</template>
