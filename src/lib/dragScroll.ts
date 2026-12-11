/**
 * Sideways scrolling for a chip row with a mouse: the wheel scrolls it, and so does dragging it
 * with the left button (touch and touchpads scroll natively). A drag that moved more than a few
 * pixels swallows the click that ends it, so letting go over a chip doesn't pick it.
 */
import { ref } from "vue";

const DRAG_THRESHOLD = 5;

export function useDragScroll() {
  const dragging = ref(false);
  let startX = 0;
  let startScroll = 0;
  let el: HTMLElement | null = null;
  let pointerId = -1;
  let suppressClick = false;

  function onWheel(e: WheelEvent) {
    const target = e.currentTarget as HTMLElement;
    if (Math.abs(e.deltaY) <= Math.abs(e.deltaX)) return;
    e.preventDefault();
    target.scrollLeft += e.deltaY;
  }

  function onPointerDown(e: PointerEvent) {
    if (e.pointerType !== "mouse" || e.button !== 0) return;
    el = e.currentTarget as HTMLElement;
    pointerId = e.pointerId;
    startX = e.clientX;
    startScroll = el.scrollLeft;
    suppressClick = false;
    window.addEventListener("pointermove", onPointerMove);
    window.addEventListener("pointerup", onPointerUp);
    window.addEventListener("pointercancel", onPointerUp);
  }

  function onPointerMove(e: PointerEvent) {
    if (!el || e.pointerId !== pointerId) return;
    const dx = e.clientX - startX;
    if (!dragging.value && Math.abs(dx) < DRAG_THRESHOLD) return;
    if (!dragging.value) {
      dragging.value = true;
      el.setPointerCapture?.(pointerId);
    }
    e.preventDefault();
    el.scrollLeft = startScroll - dx;
  }

  function onPointerUp(e: PointerEvent) {
    if (e.pointerId !== pointerId) return;
    if (dragging.value) {
      suppressClick = true;
      // No click follows when the button is let go outside the row.
      setTimeout(() => (suppressClick = false));
    }
    dragging.value = false;
    if (el?.hasPointerCapture?.(pointerId)) el.releasePointerCapture(pointerId);
    el = null;
    pointerId = -1;
    window.removeEventListener("pointermove", onPointerMove);
    window.removeEventListener("pointerup", onPointerUp);
    window.removeEventListener("pointercancel", onPointerUp);
  }

  /** Bind in the capture phase (`@click.capture`) on the row. */
  function onClickCapture(e: MouseEvent) {
    if (!suppressClick) return;
    suppressClick = false;
    e.preventDefault();
    e.stopPropagation();
  }

  return { dragging, onWheel, onPointerDown, onClickCapture };
}
