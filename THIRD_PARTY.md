# Third-party material

The [MIT licence](LICENSE) covers the code, the documentation and the icon of Quran Reader. It does not
cover the material below, which keeps its own terms.

## In this repository

**Fonts:** `assets/hafs.ttf`, `assets/warsh.ttf`, `assets/soosi.ttf`
© King Fahd Glorious Quran Printing Complex (KFGQPC), Madinah. Free to use, copy and distribute. They may not
be sold or modified, so they are *not* open source, and the files here are unchanged. Full text:
[assets/LICENSE-KFGQPC.txt](assets/LICENSE-KFGQPC.txt).

**Quran text:** `data/text/*.json`
The Uthmani text of the King Fahd Complex. Hafs was fetched from the [Quran.com](https://quran.com) API; Warsh
and As-Soosi from [thetruetruth/quran-data-kfgqpc](https://github.com/thetruetruth/quran-data-kfgqpc), which
states no licence of its own. Only the packaging was changed: the text is split into words and the aya numbers are
left out. `tools/fetch_data.py` does this and can be used to check it.

## Downloaded when you install

**Alignment model:** [parseh/aligner-ar](https://huggingface.co/parseh/aligner-ar), Apache 2.0. Derived from
[jonatasgrosman/wav2vec2-large-xlsr-53-arabic](https://huggingface.co/jonatasgrosman/wav2vec2-large-xlsr-53-arabic),
which builds on facebook/wav2vec2-large-xlsr-53. Trained on Mozilla Common Voice (CC0) and the Arabic Speech Corpus
(CC BY 4.0).

**ONNX Runtime**, MIT, and the **Rust libraries** in `Cargo.lock`, under permissive licences (mostly MIT
or Apache 2.0) apart from four under MPL 2.0. They are fetched by Cargo and their source is not copied here.

ffmpeg is run as a separate program and is not included.

## Recordings

None are included. Recitations usually belong to the reciter or publisher, so please do not add any to this
repository or to issues.
