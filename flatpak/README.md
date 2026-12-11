# Flatpak (Flathub)

App id: `rs.trimedia.apps.airglow_fm`, from the domain `airglow-fm.apps.trimedia.rs` (Flatpak ids
can't have a dash except in the last part, so it is written as an underscore). The window's
Wayland app id is still the binary name `airglow-fm`; the desktop file matches it with
`StartupWMClass=airglow-fm`.

| File | What |
| --- | --- |
| `rs.trimedia.apps.airglow_fm.yml` | Manifest: GNOME 51 runtime, Rust and Node 24 SDK extensions, builds from source. |
| `cargo-sources.json`, `node-sources.json` | Every crate and npm package, so the build runs offline. Generated. |
| `rs.trimedia.apps.airglow_fm.metainfo.xml` | AppStream: store text, screenshots, releases. |
| `rs.trimedia.apps.airglow_fm.desktop` | Launcher entry. |
| `modules/` | libayatana-appindicator (the tray icon) and its build dependencies, copied from Flathub's shared modules. |
| `../docs/screenshots/` | Store screenshots (the window at 2×, dark and light), served from GitHub. |

## How the build works

Flathub builds on its own servers with no network, so all sources must be listed up front.
The manifest runs `npm ci --offline` and `npm run build` (the UI into `dist/`), then
`cargo build --release --features tauri/custom-protocol` (what `tauri build` does, without the
Tauri CLI) and installs the binary, desktop file, metainfo, icons and license notices. FDK AAC
is compiled from source by `fdk-aac-sys` like everywhere else; its notice is installed in
`/app/share/licenses/rs.trimedia.apps.airglow_fm/`.

When `src-tauri/Cargo.lock` or `package-lock.json` changes, run `scripts/flatpak-sources.sh`
and commit the two JSON files. The **Flatpak** CI workflow builds the manifest exactly like
Flathub and fails if they are stale.

## Build and test locally

```sh
flatpak install flathub org.gnome.Sdk//51 org.freedesktop.Sdk.Extension.rust-stable//26.08 \
  org.freedesktop.Sdk.Extension.node24//26.08 org.flatpak.Builder
cd flatpak
flatpak run org.flatpak.Builder --user --install --force-clean build-dir rs.trimedia.apps.airglow_fm.yml
flatpak run rs.trimedia.apps.airglow_fm
flatpak run --command=flatpak-builder-lint org.flatpak.Builder manifest rs.trimedia.apps.airglow_fm.yml
```

## Releasing

1. Bump `version` in `package.json`, add a `<release>` to the metainfo, merge, then tag
   (`git tag v1.0.0 && git push --tags`). Keep `CHANGELOG.md` in step with the release notes.
2. The Flathub copy of the manifest is this file with the `type: dir` source replaced by the
   tagged release:

   ```yaml
   sources:
     - type: git
       url: https://github.com/mcrio/Mcrio.AirglowFM.git
       tag: v1.0.0
       commit: <full commit hash of the tag>
     - node-sources.json
     - cargo-sources.json
   ```

   Copy `node-sources.json`, `cargo-sources.json` and the `modules/` folder next to it.

### First submission

1. The repository must be public.
2. Fork `github.com/flathub/flathub`, branch from `new-pr`, add the manifest and the two
   sources files, and open a pull request against `new-pr` titled
   "Add rs.trimedia.apps.airglow_fm".
3. After review, Flathub creates `github.com/flathub/rs.trimedia.apps.airglow_fm` and gives
   you write access. Later releases are pull requests there (update tag, commit and sources).

### Verified badge

Log in to flathub.org, open the Developer Portal → the app → Verification, and put the token
it shows in `https://trimedia.rs/.well-known/org.flathub.VerifiedApps.txt` (a redirect to
`www.trimedia.rs` is fine, HTTPS is required) or in a DNS TXT record `_flathub.trimedia.rs`.
Flathub checks `trimedia.rs`: the first two parts of the app id.
