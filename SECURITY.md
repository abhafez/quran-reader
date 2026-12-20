# Security

Please report a vulnerability privately, through
[Report a vulnerability](https://github.com/abhafez/quran-reader/security/advisories/new), and not in a public issue.
Fixes are made to the latest version only.

Useful to know: the app does not use the network. Only `install.sh` does, to fetch the Rust libraries, ONNX Runtime
and the alignment model, whose checksum it verifies. The app runs `ffmpeg` on the recordings you choose.
