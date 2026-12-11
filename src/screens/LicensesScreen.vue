<script setup lang="ts">
import { computed, onMounted, ref, shallowRef } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../components/AppIcon.vue";
import { api } from "../lib/api";
import { type LicenseData, type LicensedPackage, loadLicenses } from "../lib/licenses";

/** Every open-source component in the app, with its license files as published. */
const emit = defineEmits<{ back: [] }>();
const { t } = useI18n();

const data = shallowRef<LicenseData | null>(null);
const failed = ref(false);
onMounted(async () => {
  try {
    data.value = await loadLicenses();
  } catch {
    failed.value = true;
  }
});

const query = ref("");
const open = ref<string | null>(null);

const keyOf = (p: LicensedPackage) => `${p.kind}:${p.name}@${p.version}`;

/** FDK AAC first: its notice is the one the app must show. */
const packages = computed(() => {
  const all = data.value?.packages ?? [];
  const q = query.value.trim().toLowerCase();
  const list = q
    ? all.filter((p) => p.name.toLowerCase().includes(q) || p.license.toLowerCase().includes(q))
    : all;
  return [...list.filter((p) => p.kind === "native"), ...list.filter((p) => p.kind !== "native")];
});

function toggle(p: LicensedPackage) {
  const k = keyOf(p);
  open.value = open.value === k ? null : k;
}

async function openRepo(url: string) {
  try {
    await api.openUrl(url);
  } catch {
    // The URL is shown as text too, so nothing is lost.
  }
}
</script>

<template>
  <main class="flex h-full flex-col gap-4 p-5">
    <header class="flex h-11 shrink-0 items-center gap-2">
      <button class="icon-button" :aria-label="t('common.back')" @click="emit('back')">
        <AppIcon name="back" />
      </button>
      <span class="grow text-center text-[17px] font-bold">{{ t("licenses.title") }}</span>
      <span class="size-11 shrink-0" />
    </header>

    <label
      class="flex h-11 shrink-0 items-center gap-2.5 rounded-full border px-4 text-muted focus-within:border-accent"
      :style="{ background: 'var(--ag-surface)', borderColor: 'var(--ag-surface-border)' }"
    >
      <AppIcon name="search" :size="16" />
      <span class="sr-only">{{ t("licenses.filterLabel") }}</span>
      <input
        v-model="query"
        type="search"
        class="min-w-0 grow bg-transparent text-sm text-fg outline-none placeholder:text-muted"
        :placeholder="t('licenses.filterPlaceholder')"
      />
    </label>

    <p class="-mt-1 m-0 px-1 text-xs leading-snug text-muted">
      {{ t("licenses.intro") }}
    </p>

    <div v-if="!data" class="px-1 text-[13px] text-muted">
      {{ failed ? t("licenses.loadFailed") : t("common.loading") }}
    </div>

    <ul v-else class="m-0 -mt-1 flex min-h-0 grow list-none flex-col gap-1 overflow-y-auto p-0">
      <li v-for="p in packages" :key="keyOf(p)" class="flex flex-col">
        <button
          class="flex min-h-11 w-full items-center gap-3 rounded-[14px] px-3 py-1.5 text-left text-fg"
          :class="open === keyOf(p) ? 'bg-surface' : ''"
          :aria-expanded="open === keyOf(p)"
          @click="toggle(p)"
        >
          <span class="flex min-w-0 grow flex-col">
            <span class="truncate text-[13px] font-semibold">
              {{ p.name }} <span v-if="p.version" class="font-normal text-muted">{{ p.version }}</span>
            </span>
            <span class="truncate text-xs text-muted">{{ p.license }}</span>
          </span>
          <AppIcon
            name="chevronDown"
            :size="16"
            class="shrink-0 text-muted transition-transform"
            :class="open === keyOf(p) ? 'rotate-180' : ''"
          />
        </button>
        <div v-if="open === keyOf(p)" class="flex flex-col gap-2 px-3 pt-1 pb-3">
          <button
            v-if="p.repository"
            class="flex min-h-9 items-center gap-1.5 self-start truncate text-xs font-semibold text-accent"
            @click="openRepo(p.repository)"
          >
            <span class="truncate">{{ p.repository.replace(/^https?:\/\//, "") }}</span>
            <AppIcon name="external" :size="12" class="shrink-0" />
          </button>
          <pre
            v-for="text in p.texts"
            :key="text"
            class="m-0 max-h-64 overflow-auto rounded-xl border border-line bg-control p-3 font-mono text-[11px] leading-snug whitespace-pre-wrap text-fg select-text"
            >{{ data.texts[text] }}</pre
          >
          <p v-if="p.texts.length === 0" class="m-0 text-xs text-muted">
            {{ t("licenses.noFile", { license: p.license }) }}
          </p>
        </div>
      </li>
      <li v-if="packages.length === 0" class="px-1 text-[13px] text-muted">
        {{ t("licenses.noMatch", { query }) }}
      </li>
    </ul>
  </main>
</template>
