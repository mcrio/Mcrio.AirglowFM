<script setup lang="ts">
import { useI18n } from "vue-i18n";
import AppIcon from "../components/AppIcon.vue";
import FavoritesFile from "../components/FavoritesFile.vue";
import NowPlayingBar from "../components/NowPlayingBar.vue";
import ToggleSwitch from "../components/ToggleSwitch.vue";
import { endonym } from "../i18n";
import { about } from "../lib/about";
import { errorText } from "../lib/errors";
import { useLanguageStore } from "../stores/language";
import { usePlayerStore } from "../stores/player";
import { useScheduleStore } from "../stores/schedule";
import { useStartupStore } from "../stores/startup";
import { type ThemeMode, useThemeStore } from "../stores/theme";
import { useTrayStore } from "../stores/tray";

/** Settings, behind the gear on the player: theme (System, Light, Dark), volume normalization, the
 *  equalizer and the weekly schedule (each opens its own screen), Startup, "Close to tray", favorites export and
 *  import, the UI language (opens the Language screen) and About. Every choice is saved by its store. */
const emit = defineEmits<{ back: []; navigate: ["equalizer" | "schedule" | "language" | "about" | "player"] }>();

const { t } = useI18n();
const theme = useThemeStore();
const language = useLanguageStore();
const tray = useTrayStore();
const schedule = useScheduleStore();
const player = usePlayerStore();
const startup = useStartupStore();

const THEMES: { mode: ThemeMode; icon: "monitor" | "sun" | "moon"; label: string }[] = [
  { mode: "system", icon: "monitor", label: "settings.system" },
  { mode: "light", icon: "sun", label: "settings.light" },
  { mode: "dark", icon: "moon", label: "settings.dark" },
];
</script>

<template>
  <main class="flex h-full flex-col gap-4 p-5">
    <header class="flex h-11 shrink-0 items-center gap-2">
      <button class="icon-button" :aria-label="t('common.back')" @click="emit('back')">
        <AppIcon name="back" />
      </button>
      <h1 class="m-0 grow text-center text-[17px] font-bold">{{ t("settings.title") }}</h1>
      <span class="size-11 shrink-0" />
    </header>

    <div class="flex min-h-0 grow flex-col gap-6 scroll-list">
      <section class="flex shrink-0 flex-col gap-2.5" aria-labelledby="settings-theme">
        <h2 id="settings-theme" class="m-0 text-[13px] font-semibold tracking-[0.04em] text-muted uppercase">
          {{ t("settings.theme") }}
        </h2>
        <div
          class="grid grid-cols-3 gap-1 rounded-[20px] border p-1"
          :style="{ background: 'var(--ag-surface)', borderColor: 'var(--ag-surface-border)' }"
          role="radiogroup"
          :aria-label="t('settings.theme')"
        >
          <button
            v-for="o in THEMES"
            :key="o.mode"
            class="flex h-[60px] min-w-0 flex-col items-center justify-center gap-1 rounded-2xl px-1 text-[13px] transition-colors"
            :class="theme.mode === o.mode ? 'bg-fg font-semibold text-bg' : 'text-fg'"
            role="radio"
            :aria-checked="theme.mode === o.mode"
            @click="theme.set(o.mode)"
          >
            <AppIcon :name="o.icon" :size="18" />
            <span class="max-w-full truncate">{{ t(o.label) }}</span>
          </button>
        </div>
      </section>

      <section class="flex shrink-0 flex-col gap-2.5" aria-labelledby="settings-playback">
        <h2 id="settings-playback" class="m-0 text-[13px] font-semibold tracking-[0.04em] text-muted uppercase">
          {{ t("settings.playback") }}
        </h2>
        <div
          class="flex items-center gap-3 rounded-[20px] border py-1 pr-3 pl-4 text-[13px]"
          :style="{ background: 'var(--ag-surface)', borderColor: 'var(--ag-surface-border)' }"
        >
          <span class="flex min-w-0 grow flex-col gap-0.5 py-2">
            <span class="font-semibold text-fg">{{ t("settings.normalizeVolume") }}</span>
            <span class="text-xs text-muted">{{ t("settings.normalizeVolumeHint") }}</span>
          </span>
          <ToggleSwitch
            :checked="player.normalizeVolume"
            :label="t('settings.normalizeVolume')"
            @toggle="player.setNormalizeVolume(!player.normalizeVolume)"
          />
        </div>
        <div
          class="flex flex-col rounded-[20px] border px-4 py-1 text-[13px]"
          :style="{ background: 'var(--ag-surface)', borderColor: 'var(--ag-surface-border)' }"
        >
          <button
            class="flex h-12 items-center gap-3 border-b border-divider text-left text-fg"
            @click="emit('navigate', 'equalizer')"
          >
            <AppIcon name="eq" :size="18" class="shrink-0 text-muted" />
            <span class="grow truncate font-semibold">{{ t("equalizer.title") }}</span>
            <span class="shrink-0 text-muted">{{ t(player.eq.enabled ? "equalizer.stateOn" : "equalizer.stateOff") }}</span>
            <AppIcon name="chevronRight" :size="16" class="shrink-0 text-muted" />
          </button>
          <button class="flex h-12 items-center gap-3 text-left text-fg" @click="emit('navigate', 'schedule')">
            <AppIcon name="clock" :size="18" class="shrink-0 text-muted" />
            <span class="grow truncate font-semibold">{{ t("schedule.title") }}</span>
            <span class="shrink-0 text-muted">{{ t(schedule.schedule.enabled ? "schedule.on" : "schedule.off") }}</span>
            <AppIcon name="chevronRight" :size="16" class="shrink-0 text-muted" />
          </button>
        </div>
      </section>

      <section class="flex shrink-0 flex-col gap-2.5" aria-labelledby="settings-startup">
        <h2 id="settings-startup" class="m-0 text-[13px] font-semibold tracking-[0.04em] text-muted uppercase">
          {{ t("settings.startup") }}
        </h2>
        <div
          class="flex items-center gap-3 rounded-[20px] border py-1 pr-3 pl-4 text-[13px]"
          :style="{ background: 'var(--ag-surface)', borderColor: 'var(--ag-surface-border)' }"
        >
          <span class="flex min-w-0 grow flex-col gap-0.5 py-2">
            <span class="font-semibold text-fg">{{ t("settings.playOnStartup") }}</span>
            <span class="text-xs text-muted">{{ t("settings.playOnStartupHint") }}</span>
            <span v-if="startup.enabled && schedule.schedule.enabled" class="text-xs text-accent">
              {{ t("settings.playOnStartupScheduled") }}
            </span>
            <span v-if="startup.error" class="text-xs text-fg" role="alert">{{ errorText(startup.error) }}</span>
          </span>
          <ToggleSwitch
            :checked="startup.enabled"
            :label="t('settings.playOnStartup')"
            @toggle="startup.set(!startup.enabled)"
          />
        </div>
      </section>

      <section
        class="flex shrink-0 items-center gap-3 rounded-[20px] border py-1 pr-3 pl-4 text-[13px]"
        :style="{ background: 'var(--ag-surface)', borderColor: 'var(--ag-surface-border)' }"
      >
        <span class="flex min-w-0 grow flex-col gap-0.5 py-2">
          <span class="font-semibold text-fg">{{ t("settings.closeToTray") }}</span>
          <span class="text-xs text-muted">{{ t("settings.closeToTrayHint") }}</span>
        </span>
        <ToggleSwitch
          :checked="tray.closeToTray"
          :label="t('settings.closeToTray')"
          @toggle="tray.setCloseToTray(!tray.closeToTray)"
        />
      </section>

      <FavoritesFile />

      <section
        class="flex shrink-0 flex-col rounded-[20px] border px-4 py-1 text-[13px]"
        :style="{ background: 'var(--ag-surface)', borderColor: 'var(--ag-surface-border)' }"
      >
        <!-- The globe and the endonym stay recognizable whatever language the UI is in. -->
        <button
          class="flex h-12 items-center gap-3 border-b border-divider text-left text-fg"
          @click="emit('navigate', 'language')"
        >
          <AppIcon name="globe" :size="18" class="shrink-0 text-muted" />
          <span class="grow font-semibold">{{ t("language.title") }}</span>
          <span class="min-w-0 truncate text-muted">{{ endonym(language.active) }}</span>
          <AppIcon name="chevronRight" :size="16" class="shrink-0 text-muted" />
        </button>
        <button class="flex h-12 items-center gap-3 text-left text-fg" @click="emit('navigate', 'about')">
          <AppIcon name="info" :size="18" class="shrink-0 text-muted" />
          <span class="grow truncate font-semibold">{{ t("settings.about") }}</span>
          <span class="shrink-0 text-muted">{{ about.version }}</span>
          <AppIcon name="chevronRight" :size="16" class="shrink-0 text-muted" />
        </button>
      </section>
    </div>

    <NowPlayingBar @open="emit('navigate', 'player')" />
  </main>
</template>
