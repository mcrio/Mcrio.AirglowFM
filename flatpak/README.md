# Flatpak (Flathub)

App id: `rs.trimedia.apps.airglow_fm`, from the domain `airglow-fm.apps.trimedia.rs` (Flatpak ids
can't have a dash except in the last part, so it is written as an underscore). The window's
Wayland app id is still the binary name `airglow-fm`; the desktop file matches it with
`StartupWMClass=airglow-fm`.

| File | What |
| --- | --- |
| `rs.trimedia.apps.airglow_fm.yml` | Manifest. GNOME 51 runtime; installs the prebuilt tarball. |
| `rs.trimedia.apps.airglow_fm.metainfo.xml` | AppStream: store text, screenshots, releases. |
| `rs.trimedia.apps.airglow_fm.desktop` | Launcher entry. |
| `screenshots/` | Store screenshots (800 × 1440, the 400 × 720 window at 2×). |

## Why a prebuilt tarball

Flathub builds every app on its own servers from the manifest, with no network during the
build, and every source must be downloadable from a public URL. An open-source app is built
from its source; a closed-source app may instead ship a prebuilt archive from a public URL.
The repository is private, so the manifest repackages the tarball made by
`scripts/flatpak-bundle.sh`. The FDK AAC decoder is compiled into the binary, and its notice
is installed in `/app/share/licenses/rs.trimedia.apps.airglow_fm/`.

If the source is published later, switch to a from-source manifest (git source plus
`cargo-sources.json` and `node-sources.json` from flatpak-builder-tools), and change
`project_license` in the metainfo to the chosen license (never GPL, see FDK AAC).

## Build and test locally

```sh
scripts/flatpak-bundle.sh                     # release build + dist-flatpak/*.tar.gz + .sha256
flatpak install flathub org.gnome.Platform//51 org.gnome.Sdk//51 org.flatpak.Builder
cd flatpak
flatpak run org.flatpak.Builder --user --install --force-clean build-dir rs.trimedia.apps.airglow_fm.yml
flatpak run rs.trimedia.apps.airglow_fm
flatpak run --command=flatpak-builder-lint org.flatpak.Builder manifest rs.trimedia.apps.airglow_fm.yml
flatpak run --command=flatpak-builder-lint org.flatpak.Builder appstream rs.trimedia.apps.airglow_fm.metainfo.xml
```

The tarball's file name carries the version from `tauri.conf.json`; update the `path` in the
manifest when the version changes.

## Release to Flathub

1. Tag the release (`v0.1.0`). The **Linux release** workflow builds the tarball and attaches
   it, with its sha256, to the run as an artifact.
2. Upload the tarball and `screenshots/` to a public HTTPS location, for example
   `https://www.trimedia.rs/airglow-fm/`. The metainfo already points screenshots there.
3. In the manifest, replace `path:` with `url:` (the public tarball) and `sha256:`.
4. Add a `<release>` entry to the metainfo for each new version.
5. First submission: open a pull request against the `new-pr` branch of
   `github.com/flathub/flathub` with the manifest. After review, Flathub creates
   `github.com/flathub/rs.trimedia.apps.airglow_fm`; later releases are pull requests there.
6. Verification badge: in the Flathub developer portal, open the app, choose Verification and
   put the token in `https://trimedia.rs/.well-known/org.flathub.VerifiedApps.txt` (a redirect
   to www is fine) or in a DNS TXT record `_flathub.trimedia.rs`. Flathub checks `trimedia.rs`,
   the first two parts of the app id.
