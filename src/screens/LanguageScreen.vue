<script setup lang="ts">
import { useI18n } from "vue-i18n";
import AppIcon from "../components/AppIcon.vue";
import LanguagePicker from "../components/LanguagePicker.vue";
import NowPlayingBar from "../components/NowPlayingBar.vue";

/** UI language, reached from About; closes once a language is picked. The list is `LanguagePicker`. */
const emit = defineEmits<{ back: []; navigate: ["player"] }>();
const { t } = useI18n();
</script>

<template>
  <main class="flex h-full flex-col gap-4 p-5">
    <header class="flex h-11 shrink-0 items-center gap-2">
      <button class="icon-button" :aria-label="t('common.back')" @click="emit('back')">
        <AppIcon name="back" />
      </button>
      <h1 class="m-0 grow text-center text-[17px] font-bold">{{ t("language.title") }}</h1>
      <span class="size-11 shrink-0" />
    </header>

    <div class="flex min-h-0 grow flex-col overflow-y-auto">
      <LanguagePicker class="shrink-0" @picked="emit('back')" />
    </div>

    <NowPlayingBar @open="emit('navigate', 'player')" />
  </main>
</template>
