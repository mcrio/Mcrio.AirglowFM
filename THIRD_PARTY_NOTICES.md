# Third-party notices

Airglow FM is built on open-source libraries. Most use MIT, Apache-2.0 or MPL-2.0 licenses
(see each crate and npm package). One component has its own license and must ship its notice
with every build:

## Fraunhofer FDK AAC

Airglow FM decodes AAC and HE-AAC streams with the Fraunhofer FDK AAC library, compiled in
through the `fdk-aac-sys` crate and `symphonia-adapter-fdk-aac`.

- License: the FDK AAC license, full text in [`licenses/FDK-AAC-NOTICE.txt`](licenses/FDK-AAC-NOTICE.txt).
  It is bundled with the app (`tauri.conf.json` → `bundle.resources`).
- The library is used unmodified.
- The license grants **no patent rights**. It is not compatible with the GPL, so Airglow FM
  must not be released under the GPL while it includes FDK AAC.

## Symphonia

Audio demuxing and MP3/Vorbis/FLAC decoding: [Symphonia](https://github.com/pdeljanov/Symphonia), MPL-2.0.

## DM Sans

UI font, bundled through `@fontsource-variable/dm-sans`: SIL Open Font License 1.1.
