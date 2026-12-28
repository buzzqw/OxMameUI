# Dependency review — 2026-09-05

The audit repair updates the lockfile to compatible releases and upgrades direct
quick-xml to 0.41 and webbrowser to 1.2. The
unused direct naga, glsl-lang and glslang dependencies were removed: nothing
used their APIs.
This also removes the unmaintained smartstring and instant dependency paths.

Run `cargo deny --locked check advisories` with cargo-deny 0.20.2 or newer.
The check fails on vulnerabilities, unsoundness, yanked releases, and new
unmaintained advisories. CI runs the same check. Rust 1.88 is the declared
minimum because the application uses Rust 2024 let chains; the lockfile is
resolved for that minimum.

## Update — 2026-12-05

Advisories published after the September review made the check fail. This
update resolves every vulnerability, unsoundness and yanked finding by moving
to fixed releases:

- **zip 4.6 → 9.7.** Fixes RUSTSEC-2026-0367, -0368, -0369, -0429, -0545 and
  -0548. zip 9.8 and newer require Rust 1.89, so 9.7 is the newest series the
  declared Rust 1.88 minimum can use; a later zip fix may require raising the
  minimum. The application only opens artwork archives and reads entries; it
  never extracts to disk. zip 9 returns entry names as a `Result`, and an entry
  whose name cannot be decoded is skipped. Its LZMA/XZ support moved from the C
  `liblzma` library to the pure-Rust `lzma-rust2`.
- **zstd, zstd-safe, zstd-sys.** Fixes RUSTSEC-2026-0391, -0395 to -0406 and
  -0410.
- **url 2.5.9** (RUSTSEC-2026-0592) and **rustix 1.1.6** (RUSTSEC-2026-0486).
- **Yanked releases** of async-executor, clipboard-win and pin-project-lite
  were replaced by newer patch releases.
- **chrono removed** (RUSTSEC-2026-0543, unmaintained). It was a direct
  dependency with two call sites. They now use `time`, which zip already
  brings in. Last-played timestamps are written as RFC 3339 in UTC
  instead of local time with an offset.

## Update — 2026-12-26

The old Dock and Classic interfaces were removed, and with them `tantivy` (until
then pinned to a Git commit), `egui_dock`, `fuzzy-matcher`, `thiserror` and
`lazy_static`.

`tempfile`, until then only used by the tests, now also holds the messages of a
running MAME.

## Update — 2026-12-28

- **serde_json 1.0.157.** Fixes RUSTSEC-2026-0649, -0650 and -0659.
- **zbus 5.19.1.** Fixes RUSTSEC-2026-0724.
- **Yanked releases** of owned_ttf_parser, serde, serde_core and serde_derive were
  replaced by newer patch releases. owned_ttf_parser 0.25.3 needs ab_glyph 0.2.33.

## Remaining exceptions

Five maintenance-only advisories remain explicitly recorded in `deny.toml`:

- **RUSTSEC-2024-0436 / paste 1.0.15.** Required by image codec
  dependencies. It is a compile-time procedural macro, not a runtime input
  parser. Remove the exception when the image stack moves to a maintained
  replacement. [Advisory](https://rustsec.org/advisories/RUSTSEC-2024-0436.html).
- **RUSTSEC-2026-0192 / ttf-parser 0.25.1.** Required by ab_glyph in egui's
  epaint stack and the Wayland decoration stack. The application font assets
  are bundled; it does not offer user font import. This reduces the input
  exposure but does not restore upstream maintenance. Remove the exception
  when the supported GUI/font stack replaces it. [Advisory](https://rustsec.org/advisories/RUSTSEC-2026-0192.html).
- **RUSTSEC-2026-0370, -0371, -0372 / zvariant 5.15.0, zbus_names 4.3.4,
  zvariant_derive 5.15.0.** These crates were merged into zbus 6 and are no
  longer released on their own. zbus 5.19 still depends on them, and zbus 5 is
  required by two paths: rfd 0.15 through ashpd (portal file dialogs), and
  egui 0.32 through accesskit_unix and atspi (screen-reader support). Neither
  can be dropped without losing a feature. Remove the three exceptions when
  both paths use zbus 6 or newer.
  [Announcement](https://github.com/z-galaxy/zbus/issues/2043).

These are not claims that upstream maintenance has been fixed. No vulnerability
or unsoundness advisory is exempted, and an unused exception fails the check
so it must be removed when its dependency disappears. Reassess the
exceptions during the next GUI/dependency upgrade.
