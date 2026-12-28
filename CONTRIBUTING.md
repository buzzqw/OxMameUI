# Contributing

Bug reports, ideas, translations and code are welcome, in English or Italian.

## Reporting a problem

Open an issue and fill in the form. Leave out links to ROMs, and check the text
you paste for private folder names.

## Translations

A language is one YAML file and needs no code: see [docs/LANGUAGES.md](docs/LANGUAGES.md).
To ship it with the program, put it in `assets/locales/` and add it to `EMBEDDED` in
`src/i18n.rs`.

## Code

`./install-dev.sh` installs Rust and the libraries. Before opening a pull request, run
what CI runs:

```bash
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --bin oxmameui --locked
python3 tests/installer-regressions.py
```

- Keep a pull request to one subject, and add a test where it makes sense.
- Text shown to the user goes through `tr!` or `trf!`, with an entry in every file of
  `assets/locales/`.
- Describe what users will notice in `CHANGELOG.md`, under **Unreleased**.
- Do not add ROMs, MAME programs or artwork packs.

For larger changes, open an issue first, so that no work is wasted.

Contributions are accepted under the license of the project, [GPL-3.0](LICENSE).
