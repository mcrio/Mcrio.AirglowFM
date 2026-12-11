<script setup lang="ts">
import { ref } from "vue";
import appIcon from "../../assets/icon/airglow-fm.svg?url";
import AppIcon from "../components/AppIcon.vue";
import { about, linkLabel } from "../lib/about";
import { api } from "../lib/api";

/** About: app name and version, publisher and contact, Radio Browser credit, link to licenses. */
const emit = defineEmits<{ back: []; navigate: ["licenses"] }>();

const error = ref("");
async function open(url: string) {
  error.value = "";
  try {
    await api.openUrl(url);
  } catch (e) {
    error.value = `Couldn't open the link: ${e}`;
  }
}
</script>

<template>
  <main class="flex h-full flex-col gap-4 p-5">
    <header class="flex h-11 shrink-0 items-center gap-2">
      <button class="icon-button" aria-label="Back" @click="emit('back')">
        <AppIcon name="back" />
      </button>
      <span class="grow text-center text-[17px] font-bold">About</span>
      <span class="size-11 shrink-0" />
    </header>

    <div class="flex min-h-0 grow flex-col gap-4 overflow-y-auto">
      <div class="flex flex-col items-center gap-0.5 text-center">
        <img :src="appIcon" alt="" width="80" height="80" class="mb-1.5 size-20" draggable="false" />
        <h1 class="m-0 text-2xl font-bold">{{ about.appName }}</h1>
        <span class="text-[13px] text-muted">Version {{ about.version }}</span>
      </div>

      <section
        class="flex shrink-0 flex-col rounded-[20px] border px-4 py-1 text-[13px]"
        :style="{ background: 'var(--ag-surface)', borderColor: 'var(--ag-surface-border)' }"
        aria-label="Publisher"
      >
        <div class="flex h-[42px] items-center justify-between gap-4 border-b border-divider">
          <span class="shrink-0 text-muted">Publisher</span>
          <span class="min-w-0 truncate font-semibold">{{ about.publisher }}</span>
        </div>
        <div v-if="about.developer" class="flex h-[42px] items-center justify-between gap-4 border-b border-divider">
          <span class="shrink-0 text-muted">Developed by</span>
          <span class="min-w-0 truncate font-semibold">{{ about.developer }}</span>
        </div>
        <div class="flex h-[42px] items-center justify-between gap-4 border-b border-divider">
          <span class="shrink-0 text-muted">Website</span>
          <button class="min-w-0 truncate font-semibold text-accent" :title="about.website" @click="open(about.website)">
            {{ linkLabel(about.website) }}
          </button>
        </div>
        <div class="flex h-[42px] items-center justify-between gap-4">
          <span class="shrink-0 text-muted">Support</span>
          <button
            class="min-w-0 truncate font-semibold text-accent"
            :title="`Email ${about.supportEmail}`"
            @click="open(`mailto:${about.supportEmail}`)"
          >
            {{ about.supportEmail }}
          </button>
        </div>
      </section>

      <section
        class="flex shrink-0 flex-col gap-1.5 rounded-[20px] border px-4 pt-3 pb-2 text-[13px]"
        :style="{ background: 'var(--ag-surface)', borderColor: 'var(--ag-surface-border)' }"
        aria-labelledby="about-stations"
      >
        <h2 id="about-stations" class="m-0 text-[13px] font-semibold">Station directory</h2>
        <p class="m-0 leading-snug text-muted">
          Stations come from Radio Browser, a free community directory that is not affiliated with Airglow FM.
        </p>
        <button
          class="flex h-9 items-center gap-1.5 self-start font-semibold text-accent"
          @click="open(about.radioBrowser)"
        >
          {{ linkLabel(about.radioBrowser) }}
          <AppIcon name="external" :size="14" />
        </button>
      </section>

      <div class="flex shrink-0 gap-2">
        <button
          class="flex h-11 flex-1 items-center justify-center gap-2 rounded-full border border-line bg-control text-[13px] font-semibold text-fg"
          @click="open(about.sourceCode)"
        >
          Source code
          <AppIcon name="external" :size="14" />
        </button>
        <button
          class="flex h-11 flex-1 items-center justify-center gap-1.5 rounded-full border border-line bg-control text-[13px] font-semibold text-fg"
          @click="emit('navigate', 'licenses')"
        >
          Licenses
          <AppIcon name="chevronRight" :size="16" />
        </button>
      </div>

      <p class="m-0 mt-auto px-1 text-center text-xs leading-relaxed text-muted">
        Built with the support of an LLM, which typed tirelessly and asked for neither coffee nor credit.<br />
        © {{ about.copyrightYear }} {{ about.copyrightHolders }} · MIT License
      </p>
      <p v-if="error" class="m-0 px-1 text-center text-xs text-favorite" aria-live="polite">{{ error }}</p>
    </div>
  </main>
</template>
