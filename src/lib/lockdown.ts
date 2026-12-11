/**
 * Production builds only: no developer tools for end users.
 *
 * Release builds already ship without the WebView inspector (Tauri only enables it in debug
 * builds or with its `devtools` Cargo feature, which we don't turn on). This also removes the
 * WebView's own right-click menu (Reload, Back, ...) and swallows the usual devtools shortcuts,
 * so nothing hints at a web page. Text fields keep their menu for copy and paste.
 */
export function lockDownWebview() {
  if (!import.meta.env.PROD) return;

  window.addEventListener("contextmenu", (e) => {
    const t = e.target as HTMLElement | null;
    if (t?.closest("input, textarea, [contenteditable='true']")) return;
    e.preventDefault();
  });

  window.addEventListener(
    "keydown",
    (e) => {
      const key = e.key.toUpperCase();
      const devtools =
        key === "F12" ||
        ((e.ctrlKey || e.metaKey) && e.shiftKey && ["I", "J", "C"].includes(key)) ||
        (e.metaKey && e.altKey && ["I", "J", "C"].includes(key));
      if (devtools) {
        e.preventDefault();
        e.stopPropagation();
      }
    },
    { capture: true },
  );
}
