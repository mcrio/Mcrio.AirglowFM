# Shared modules

Copied unchanged from [flathub/shared-modules](https://github.com/flathub/shared-modules) at
commit `34add58f536223b780a3c9f077980cdaa51fc81f`:

- `libayatana-appindicator/`: libayatana-appindicator (GTK 3) with libdbusmenu, ayatana-ido and
  libayatana-indicator. Tauri's tray icon loads it at runtime on Linux; the GNOME runtime
  doesn't include it.
- `intltool/`: a build dependency of the above (referenced as `../intltool/intltool-0.51.json`).

To update, copy the same folders from a newer shared-modules commit and update the hash above.
