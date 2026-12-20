#!/bin/sh
# Build Quran Reader, then add it to the app menu and fetch the alignment model if missing.
set -e
cd "$(dirname "$0")"
for tool in cargo ffmpeg ffprobe curl; do
    command -v "$tool" >/dev/null || { echo "Please install $tool first (see README.md)." >&2; exit 1; }
done
cargo build --release
install -Dm755 target/release/quran-reader "$HOME/.local/bin/quran-reader"
model="$HOME/.local/share/quran-reader/model/model.int8.onnx"
if [ ! -f "$model" ]; then
    mkdir -p "$(dirname "$model")"
    echo "Downloading the alignment model (356 MB)"
    curl -fL -o "$model.part" https://huggingface.co/parseh/aligner-ar/resolve/main/model.int8.onnx
    echo "b9829586625dca46c28eaf6654c7e4d6956738eb3b128c77fcb3ef9df31e5b75  $model.part" | sha256sum -c
    mv "$model.part" "$model"
fi
install -Dm644 assets/icon.svg "$HOME/.local/share/icons/hicolor/scalable/apps/io.github.abhafez.QuranReader.svg"
mkdir -p "$HOME/.local/share/applications"
cat > "$HOME/.local/share/applications/io.github.abhafez.QuranReader.desktop" <<D
[Desktop Entry]
Type=Application
Name=Quran Reader
Comment=Listen to the Quran and follow every word on the second screen
Exec=$HOME/.local/bin/quran-reader
Icon=io.github.abhafez.QuranReader
Categories=AudioVideo;Audio;
D
echo "Done. Open Quran Reader from the app menu."
