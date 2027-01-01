<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../components/AppIcon.vue";
import NowPlayingBar from "../components/NowPlayingBar.vue";
import { api } from "../lib/api";
import { createCustomStation, findByLink, normalizeLink } from "../lib/customStation";
import { errorText } from "../lib/errors";
import { formatLabel } from "../lib/station";
import type { Station, StreamCheck } from "../lib/types";
import { useLibraryStore } from "../stores/library";
import { usePlayerStore } from "../stores/player";

/** Adds a station by its stream link, or edits one added that way (`station`). A link is saved only
 *  after the backend got sound from it. */
const props = defineProps<{ station?: Station; link?: string }>();
const emit = defineEmits<{ back: []; navigate: ["player"]; saved: [Station] }>();

const library = useLibraryStore();
const player = usePlayerStore();
const { t } = useI18n();

const link = ref(props.station?.url ?? props.link ?? "");
const name = ref(props.station?.name ?? "");
/** The name we filled in, replaced if another link brings another name; a typed one is kept. */
let filledName = "";
const saving = ref(false);
const status = ref<{ kind: "testing" | "works" | "error"; text: string } | null>(null);
const linkInput = ref<HTMLInputElement | null>(null);
const nameInput = ref<HTMLInputElement | null>(null);
/** The latest test, so leaving the field and then pressing the button tests a link only once. */
let test: { link: string; result: Promise<StreamCheck | null> } | null = null;

const title = computed(() => (props.station ? t("customStation.editTitle") : t("customStation.addTitle")));

function fail(text: string) {
  status.value = { kind: "error", text };
}

/** The typed link if it can be used; otherwise says why not. */
function usableLink(): string | null {
  const url = normalizeLink(link.value);
  if (!url) {
    fail(t("customStation.invalidLink"));
    return null;
  }
  const same = findByLink(
    library.favorites.filter((s) => s.stationuuid !== props.station?.stationuuid),
    url,
  );
  if (same) {
    fail(t("customStation.duplicate", { name: same.name }));
    return null;
  }
  return url;
}

function runTest(url: string): Promise<StreamCheck | null> {
  if (test?.link === url) return test.result;
  status.value = { kind: "testing", text: t("customStation.testing") };
  const current = { link: url, result: api.checkStream(url).then(passed, failed) };
  function passed(found: StreamCheck) {
    if (test !== current) return null;
    status.value = {
      kind: "works",
      text: t("customStation.works", { format: formatLabel(found.codec, found.bitrateKbps) }),
    };
    if (!name.value.trim() || name.value === filledName) name.value = filledName = found.name ?? "";
    return found;
  }
  function failed(e: unknown) {
    if (test !== current) return null;
    test = null;
    fail(errorText(e));
    return null;
  }
  test = current;
  return current.result;
}

/** Typing makes the last test, or one still running, meaningless. */
function onLinkInput() {
  test = null;
  status.value = null;
}

function onLinkChange() {
  if (!link.value.trim() || normalizeLink(link.value) === props.station?.url) return;
  const url = usableLink();
  if (url) void runTest(url);
}

async function save() {
  if (saving.value) return;
  const url = usableLink();
  if (!url) {
    linkInput.value?.focus();
    return;
  }
  let format = { codec: props.station?.codec ?? "", bitrate: props.station?.bitrate ?? 0 };
  if (url !== props.station?.url) {
    saving.value = true;
    const found = await runTest(url);
    saving.value = false;
    // Null too if the user left the screen meanwhile.
    if (!found) return;
    format = { codec: found.codec, bitrate: found.bitrateKbps ?? 0 };
  }
  const fields = { name: name.value.trim(), url, ...format };
  if (!fields.name) {
    fail(t("customStation.nameMissing"));
    nameInput.value?.focus();
    return;
  }
  if (props.station) {
    const edited = { ...props.station, ...fields };
    library.refresh(edited);
    void player.update(edited);
    emit("saved", edited);
  } else {
    const added = createCustomStation(fields);
    library.toggleFavorite(added);
    emit("saved", added);
  }
}

onMounted(() => {
  linkInput.value?.focus();
  if (props.link) onLinkChange();
});
onBeforeUnmount(() => (test = null));
</script>

<template>
  <main class="flex h-full flex-col gap-4 p-5">
    <header class="flex h-11 shrink-0 items-center gap-2">
      <button class="icon-button" :aria-label="t('common.back')" @click="emit('back')">
        <AppIcon name="back" />
      </button>
      <h1 class="m-0 min-w-0 grow truncate text-center text-[17px] font-bold">{{ title }}</h1>
      <span class="size-11 shrink-0" aria-hidden="true" />
    </header>

    <!-- -ml/pl: room for the focus ring, which the scrolling list would cut off. -->
    <form class="scroll-list -ml-1 flex min-h-0 grow flex-col gap-4 pl-1" novalidate @submit.prevent="save">
      <label class="flex shrink-0 flex-col gap-1.5">
        <span class="px-1 text-[13px] font-semibold">{{ t("customStation.link") }}</span>
        <input
          ref="linkInput"
          v-model="link"
          type="url"
          inputmode="url"
          class="text-field"
          placeholder="https://example.com/live.mp3"
          autocomplete="off"
          autocapitalize="off"
          spellcheck="false"
          :readonly="saving"
          aria-describedby="add-station-link-hint"
          @input="onLinkInput"
          @change="onLinkChange"
        />
        <span id="add-station-link-hint" class="px-1 text-xs leading-normal text-muted">
          {{ t("customStation.linkHint") }}
        </span>
      </label>

      <label class="flex shrink-0 flex-col gap-1.5">
        <span class="px-1 text-[13px] font-semibold">{{ t("customStation.name") }}</span>
        <input
          ref="nameInput"
          v-model="name"
          type="text"
          class="text-field"
          maxlength="120"
          :placeholder="t('customStation.namePlaceholder')"
          autocomplete="off"
          spellcheck="false"
          :readonly="saving"
        />
      </label>

      <!-- Two lines are kept free, so the button doesn't move when the result comes in. -->
      <p
        class="m-0 min-h-9 shrink-0 px-1 text-[13px] leading-[18px] wrap-anywhere"
        :class="{
          'text-muted': status?.kind === 'testing',
          'text-live': status?.kind === 'works',
          'text-favorite': status?.kind === 'error',
        }"
        aria-live="polite"
      >
        {{ status?.text }}
      </p>

      <button
        type="submit"
        class="flex h-11 shrink-0 items-center justify-center gap-2 rounded-full bg-fg text-sm font-semibold text-bg disabled:opacity-60"
        :disabled="saving"
      >
        {{ station ? t("customStation.save") : t("customStation.addTitle") }}
      </button>
      <p class="m-0 shrink-0 px-1 text-center text-xs leading-normal text-muted">{{ t("customStation.localHint") }}</p>
    </form>

    <NowPlayingBar @open="emit('navigate', 'player')" />
  </main>
</template>
