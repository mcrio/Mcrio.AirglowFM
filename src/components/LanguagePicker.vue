<script setup lang="ts">
import { useI18n } from "vue-i18n";
import { endonym, LANGUAGES } from "../i18n";
import { type LanguageChoice, useLanguageStore } from "../stores/language";
import AppIcon from "./AppIcon.vue";

/** The UI language as a radio list: "System language" first, then every translation named in its
 *  own language and sorted alphabetically. A pick applies at once, is saved and emits `picked`.
 *  Self-contained, so it can sit on any screen. */
const emit = defineEmits<{ picked: [LanguageChoice] }>();
const language = useLanguageStore();
const { t } = useI18n();

function pick(choice: LanguageChoice) {
  language.set(choice);
  emit("picked", choice);
}
</script>

<template>
  <div
    class="flex flex-col rounded-[20px] border px-4 py-1"
    :style="{ background: 'var(--ag-surface)', borderColor: 'var(--ag-surface-border)' }"
    role="radiogroup"
    :aria-label="t('language.title')"
  >
    <button
      class="flex min-h-[52px] shrink-0 items-center gap-3 border-b border-divider text-left text-fg"
      role="radio"
      :aria-checked="language.choice === 'system'"
      @click="pick('system')"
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
      v-for="(l, i) in LANGUAGES"
      :key="l.code"
      class="flex h-11 shrink-0 items-center gap-3 text-left text-sm text-fg"
      :class="i < LANGUAGES.length - 1 ? 'border-b border-divider' : ''"
      role="radio"
      :lang="l.code"
      :aria-checked="language.choice === l.code"
      @click="pick(l.code)"
    >
      <span class="grow truncate" :class="language.choice === l.code ? 'font-semibold' : ''">{{ l.name }}</span>
      <AppIcon v-if="language.choice === l.code" name="check" :size="18" class="shrink-0 text-accent" />
    </button>
  </div>
</template>
