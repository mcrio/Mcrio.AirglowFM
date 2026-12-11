# App icon

"Rising signal": radio waves rising from an airglow horizon, in the Glow palette
(violet `#a78bfa` to teal `#5eead4` on `#0b0b10`).

| File | Use |
| --- | --- |
| `airglow-fm.svg` | Master, 48 px and up. The tile sits on the macOS 824/1024 grid so it matches other dock icons. |
| `airglow-fm-small.svg` | 16 to 32 px (taskbar, title bar, tray). Fuller tile, no blur, thicker strokes. |

## Regenerating `src-tauri/icons/`

1. Render `airglow-fm.svg` to a 1024 × 1024 PNG with any SVG renderer that supports
   `feGaussianBlur` (a browser, Inkscape, `rsvg-convert`).
2. `npx tauri icon master-1024.png` from the repo root, then keep only the files that already
   exist in `src-tauri/icons/` (no `android/`, `ios/`, `64x64.png`).
3. Render `airglow-fm-small.svg` at 16, 24, 30, 32 and 44 px and overwrite `32x32.png`,
   `Square30x30Logo.png` and `Square44x44Logo.png`.
4. Rebuild the Windows icon so its small entries use the small variant:
   `magick small-16.png small-24.png small-32.png master-48.png master-64.png master-256.png src-tauri/icons/icon.ico`
