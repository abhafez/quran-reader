# Contributing

Issues and pull requests are welcome, in Arabic or English. Please be kind: the
[code of conduct](CODE_OF_CONDUCT.md) applies everywhere in the project.

By contributing you agree that your work is published under the [MIT licence](LICENSE). Only add material you
have the right to share, list anything from elsewhere in [THIRD_PARTY.md](THIRD_PARTY.md), and never add
recordings.

To build it, follow the [setup guide](docs/setup.md) up to step 2, then `cargo run --release`. The alignment model
comes with `./install.sh`.

## Before you open a pull request

```sh
cargo fmt
cargo clippy --release --all-targets
cargo test --release
```

Two more tests need your own recordings, so they are skipped by default:

```sh
QURAN_TEST_MP3=/path/to/018.mp3 cargo test --release seeks -- --ignored
cargo test --release finds_ayas -- --ignored --nocapture
```

[How it works](docs/how-it-works.md) explains the design and lists what each file does.

## The Quran text

Never edit `data/text` by hand. It is generated from its sources by `tools/fetch_data.py`, so a mistake has to
be fixed at the source or in that script. Please do not modify the fonts either; their licence forbids it.

## Good places to start

- **Another riwaya**, such as Qaloon or Ad-Doori. The King Fahd Complex publishes the text and font: add them in
  `tools/fetch_data.py`, `assets/` and `Riwaya` in `src/text.rs`.
- **Global hotkeys on other desktops**, through the GlobalShortcuts portal. See `src/hotkeys.rs`.
- **An Arabic interface.**
