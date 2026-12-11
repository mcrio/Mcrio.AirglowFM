<script setup lang="ts">
import { useI18n } from "vue-i18n";
import AppIcon from "../components/AppIcon.vue";
import NowPlayingBar from "../components/NowPlayingBar.vue";
import { endonym, LANGUAGES } from "../i18n";
import { type LanguageChoice, useLanguageStore } from "../stores/language";

/** UI language: the system's (default) or one of the translations, each named in its own
 *  language and sorted alphabetically. The pick applies at once and is saved. */
const emit = defineEmits<{ navigate: ["player"] }>();
const language = useLanguageStore();
const { t } = useI18n();

const options: { value: LanguageChoice; name: string; lang?: string }[] = LANGUAGES.map((l) => ({
  value: l.code,
  name: l.name,
  lang: l.code,
}));
</script>

<template>
  <main class="flex h-full flex-col gap-4 p-5">
    <header class="flex h-11 shrink-0 items-center gap-2">
      <button class="icon-button" :aria-label="t('common.backToPlayer')" @click="emit('navigate', 'player')">
        <AppIcon name="back" />
      </button>
      <h1 class="m-0 grow text-center text-[17px] font-bold">{{ t("language.title") }}</h1>
      <span class="size-11 shrink-0" />
    </header>

    <div
      class="flex min-h-0 grow flex-col overflow-y-auto rounded-[20px] border px-4 py-1"
      :style="{ background: 'var(--ag-surface)', borderColor: 'var(--ag-surface-border)' }"
      role="radiogroup"
      :aria-label="t('language.title')"
    >
      <button
        class="flex min-h-[52px] shrink-0 items-center gap-3 border-b border-divider text-left text-fg"
        role="radio"
        :aria-checked="language.choice === 'system'"
        @click="language.set('system')"
      >
        <span class="flex min-w-0 grow flex-col">
          <span class="truncate text-sm font-semibold">{{ t("language.system") }}</span>
          <span class="truncate text-xs text-muted">
            {{ t("language.systemHint", { language: endonym(language.systemLocale) }) }}
          </span>
        </span>
        <AppIcon v-if="language.choice === 'system'" name="check" :size="18" class="shrink-0 text-accent" />
      </button>
      <button
        v-for="(o, i) in options"
        :key="o.value"
        class="flex h-11 shrink-0 items-center gap-3 text-left text-sm text-fg"
        :class="i < options.length - 1 ? 'border-b border-divider' : ''"
        role="radio"
        :lang="o.lang"
        :aria-checked="language.choice === o.value"
        @click="language.set(o.value)"
      >
        <span class="grow truncate" :class="language.choice === o.value ? 'font-semibold' : ''">{{ o.name }}</span>
        <AppIcon v-if="language.choice === o.value" name="check" :size="18" class="shrink-0 text-accent" />
      </button>
    </div>

    <NowPlayingBar @open="emit('navigate', 'player')" />
  </main>
</template>
