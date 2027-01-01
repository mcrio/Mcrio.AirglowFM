<script setup lang="ts">
/**
 * The player's favorites. Press a row and drag it to sort the list (Esc puts it back), or press
 * Alt + Up/Down on a focused row.
 *
 * While dragging, rows are only shifted with transforms, set on the elements directly: the order
 * changes once, on the drop, and everything glides from where it was on screen to its new place.
 */
import { nextTick, onBeforeUnmount, ref, useTemplateRef, type ComponentPublicInstance } from "vue";
import { useI18n } from "vue-i18n";
import { clampOffset, edgeScrollSpeed, shiftFor } from "../lib/reorder";
import type { Station } from "../lib/types";
import { useLibraryStore } from "../stores/library";
import { usePlayerStore } from "../stores/player";
import StationRow from "./StationRow.vue";

/** `animate`: slide stations in and out as they are added and removed. */
defineProps<{ animate: boolean }>();
const emit = defineEmits<{ open: [Station] }>();

const library = useLibraryStore();
const player = usePlayerStore();
const { t } = useI18n();

/** From one row to the next: 52 px of StationRow plus the 4 px gap. */
const ROW_PITCH = 56;
/** A press that moves less than this is a click. */
const DRAG_START_PX = 5;

const group = useTemplateRef<ComponentPublicInstance>("group");
/** The station being dragged; set only once the pointer has really moved. */
const draggedId = ref<string | null>(null);
/** Tells screen readers where a row moved with the keyboard now is. */
const announcement = ref("");

interface Press {
  id: string;
  pointerId: number;
  from: number;
  to: number;
  startY: number;
  startScroll: number;
  y: number;
  /** Rows in list order, collected when the drag starts. */
  rows: HTMLElement[];
  frame: number;
  lastFrame: number;
}
let press: Press | null = null;
let swallowClick = false;
let glides: Animation[] = [];

const listEl = () => group.value!.$el as HTMLElement;

function rowsById(): Map<string, HTMLElement> {
  const rows = [...listEl().querySelectorAll<HTMLElement>("[data-station]")];
  // A row that is fading out may still be there next to a new one for the same station.
  return new Map(
    rows.filter((el) => !el.classList.contains("favorite-leave-active")).map((el) => [el.dataset.station!, el]),
  );
}

function onPointerDown(e: PointerEvent, id: string) {
  swallowClick = false;
  // Touch keeps scrolling the list.
  if (press || e.button !== 0 || e.pointerType === "touch" || library.favorites.length < 2) return;
  const from = library.favorites.findIndex((s) => s.stationuuid === id);
  press = {
    id,
    pointerId: e.pointerId,
    from,
    to: from,
    startY: e.clientY,
    startScroll: listEl().scrollTop,
    y: e.clientY,
    rows: [],
    frame: 0,
    lastFrame: 0,
  };
  window.addEventListener("pointermove", onPointerMove);
  window.addEventListener("pointerup", onPointerUp);
  window.addEventListener("pointercancel", cancel);
  window.addEventListener("blur", cancel);
  window.addEventListener("keydown", onDragKey, { capture: true });
}

function onPointerMove(e: PointerEvent) {
  if (!press || e.pointerId !== press.pointerId) return;
  // The button was let go where no event reached us, such as outside the window.
  if (!(e.buttons & 1)) return cancel();
  press.y = e.clientY;
  if (draggedId.value) return;
  if (Math.abs(press.y - press.startY) < DRAG_START_PX) return;

  const rows = rowsById();
  press.rows = library.favorites.map((s) => rows.get(s.stationuuid)!).filter(Boolean);
  if (press.rows.length !== library.favorites.length) return endPress();
  stopGlides();
  // Keeps the events coming when the pointer leaves the window.
  press.rows[press.from].setPointerCapture?.(press.pointerId);
  draggedId.value = press.id;
  press.lastFrame = performance.now();
  press.frame = requestAnimationFrame(onFrame);
}

/** Once per frame during a drag: scrolls near the edges and places the rows. */
function onFrame(now: number) {
  if (!press) return;
  const list = listEl();
  const { top, bottom } = list.getBoundingClientRect();
  const seconds = Math.min(0.05, Math.max(0, now - press.lastFrame) / 1000);
  press.lastFrame = now;
  const speed = edgeScrollSpeed(press.y, top, bottom);
  // At least one whole pixel, since some webviews round scrollTop.
  if (speed) list.scrollTop += Math.sign(speed) * Math.max(1, Math.round(Math.abs(speed) * seconds));

  const moved = press.y - press.startY + list.scrollTop - press.startScroll;
  const offset = clampOffset(moved, press.from, press.rows.length, ROW_PITCH);
  press.to = press.from + Math.round(offset / ROW_PITCH);
  press.rows.forEach((el, i) => {
    const y = i === press!.from ? offset : shiftFor(i, press!.from, press!.to) * ROW_PITCH;
    el.style.transform = y ? `translateY(${y}px)` : "";
  });
  press.frame = requestAnimationFrame(onFrame);
}

function onPointerUp(e: PointerEvent) {
  if (press && e.pointerId === press.pointerId) drop(press.to);
}

function cancel() {
  if (press) drop(press.from);
}

function onDragKey(e: KeyboardEvent) {
  if (!draggedId.value) return;
  // No other key may act on the list while a row is in the air.
  e.preventDefault();
  e.stopPropagation();
  if (e.key === "Escape") cancel();
}

function drop(to: number) {
  const { id, rows } = press!;
  const dragged = draggedId.value !== null;
  endPress();
  if (!dragged) return;
  // The click that follows the release must not open the station.
  swallowClick = true;
  setTimeout(() => (swallowClick = false));
  void glide(
    () => {
      // Vue measures the rows while it updates; without this, clearing the shift would start their
      // CSS transition there and they would jump back before gliding.
      rows.forEach((el) => Object.assign(el.style, { transition: "none", transform: "" }));
      draggedId.value = null;
      library.moveFavorite(id, to);
    },
    id,
    () => rows.forEach((el) => (el.style.transition = "")),
  );
}

function endPress() {
  if (press) cancelAnimationFrame(press.frame);
  press = null;
  window.removeEventListener("pointermove", onPointerMove);
  window.removeEventListener("pointerup", onPointerUp);
  window.removeEventListener("pointercancel", cancel);
  window.removeEventListener("blur", cancel);
  window.removeEventListener("keydown", onDragKey, { capture: true });
}

function onClick(e: MouseEvent) {
  if (!swallowClick) return;
  swallowClick = false;
  e.preventDefault();
  e.stopPropagation();
}

async function moveByKey(e: KeyboardEvent, station: Station) {
  if (!e.altKey || e.ctrlKey || e.metaKey || e.shiftKey || (e.key !== "ArrowUp" && e.key !== "ArrowDown")) return;
  e.preventDefault();
  const from = library.favorites.findIndex((s) => s.stationuuid === station.stationuuid);
  const to = from + (e.key === "ArrowUp" ? -1 : 1);
  if (from < 0 || to < 0 || to >= library.favorites.length) return;
  const focused = document.activeElement as HTMLElement | null;
  await glide(() => library.moveFavorite(station.stationuuid, to), station.stationuuid, () => {
    // Moving the row in the page can drop its focus.
    focused?.focus({ preventScroll: true });
    focused?.closest("[data-station]")?.scrollIntoView({ block: "nearest" });
  });
  announcement.value = `${station.name}: ${to + 1} / ${library.favorites.length}`;
}

function stopGlides() {
  glides.forEach((a) => a.cancel());
  glides = [];
}

/** Runs `change`, then lets every row glide from where it was to where it is now, `topId` above the others. */
async function glide(change: () => void, topId: string, settle?: () => void) {
  const before = new Map([...rowsById()].map(([id, el]) => [id, el.getBoundingClientRect().top]));
  stopGlides();
  change();
  await nextTick();
  if (!group.value) return;
  settle?.();
  if (matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  const moves = [...rowsById()].map(([id, el]) => ({ id, el, dy: (before.get(id) ?? NaN) - el.getBoundingClientRect().top }));
  glides = moves
    .filter(({ dy }) => Math.abs(dy) >= 0.5)
    .map(({ id, el, dy }) => {
      const from = { transform: `translateY(${dy}px)` };
      const to = { transform: "none" };
      // The moved row stays solid until it is nearly in place, so names don't show through each other.
      const solid = { backgroundColor: "var(--ag-dialog)", borderRadius: "14px" };
      const frames: Keyframe[] =
        id === topId
          ? [
              { ...from, ...solid, zIndex: 1 },
              { ...solid, offset: 0.8 },
              { ...to, backgroundColor: "transparent", borderRadius: "14px", zIndex: 1 },
            ]
          : [from, to];
      return el.animate(frames, {
        duration: 200,
        easing: "cubic-bezier(0.2, 0, 0, 1)",
      });
    });
}

onBeforeUnmount(endPress);
</script>

<template>
  <TransitionGroup
    ref="group"
    tag="div"
    name="favorite"
    :css="animate"
    class="relative flex flex-col gap-1 scroll-list"
    :class="{ 'is-sorting': draggedId }"
    @click.capture="onClick"
    @dragstart.prevent
  >
    <StationRow
      v-for="s in library.favorites"
      :key="s.stationuuid"
      class="favorite-row"
      :data-station="s.stationuuid"
      :station="s"
      :playing="player.station?.stationuuid === s.stationuuid && player.isActive"
      :dragging="draggedId === s.stationuuid"
      sortable
      @pointerdown="onPointerDown($event, s.stationuuid)"
      @keydown="moveByKey($event, s)"
      @play="player.play"
      @open="emit('open', $event)"
    />
    <p v-if="library.favorites.length === 0" key="empty" class="favorites-empty px-1 text-[13px] text-muted">
      {{ t("player.favoritesEmpty") }}
    </p>
    <span key="announcement" class="sr-only" aria-live="polite">{{ announcement }}</span>
  </TransitionGroup>
</template>

<style scoped>
/* A new favorite opens its space and then fades in; a removed one fades out as its space closes. */
.favorite-row.favorite-enter-active,
.favorite-row.favorite-leave-active {
  overflow: hidden;
  pointer-events: none;
}
.favorite-row.favorite-enter-active {
  transition:
    height 280ms cubic-bezier(0.2, 0, 0, 1),
    margin-top 280ms cubic-bezier(0.2, 0, 0, 1),
    opacity 220ms ease-out 80ms,
    transform 280ms cubic-bezier(0.2, 0, 0, 1) 40ms;
}
.favorite-row.favorite-leave-active {
  transition:
    height 240ms cubic-bezier(0.2, 0, 0, 1) 60ms,
    margin-top 240ms cubic-bezier(0.2, 0, 0, 1) 60ms,
    opacity 160ms ease-out,
    transform 200ms ease-in;
}
.favorite-row.favorite-enter-from,
.favorite-row.favorite-leave-to {
  height: 0;
  /* Cancels the list's 4 px gap and the row's 1 px border, which height: 0 keeps. */
  margin-top: -5px;
  opacity: 0;
  transform: translateX(-12px);
}

.favorites-empty.favorite-enter-active {
  transition: opacity 200ms ease-out 140ms;
}
/* Out of the flow, so the first favorite opens in its place rather than above it. */
.favorites-empty.favorite-leave-active {
  position: absolute;
  inset-inline: 0;
  transition: opacity 100ms ease-out;
}
.favorites-empty.favorite-enter-from,
.favorites-empty.favorite-leave-to {
  opacity: 0;
}

/* Sorting: the held row lifts off the list, the others step aside. */
.is-sorting,
.is-sorting :deep(*) {
  cursor: grabbing;
}
.is-sorting .favorite-row {
  transition: transform 180ms cubic-bezier(0.2, 0, 0, 1);
}
.is-sorting .favorite-row.is-dragging {
  z-index: 1;
  border-color: transparent;
  border-radius: 14px;
  background: var(--ag-dialog);
  box-shadow: 0 6px 20px var(--ag-glow-1);
  transition: none;
}

@media (prefers-reduced-motion: reduce) {
  .favorite-row,
  .favorites-empty {
    transition: none !important;
  }
}
</style>
