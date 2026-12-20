#!/bin/sh
# Remove Quran Reader. Your recordings are not touched.
# With --all, also remove the saved word timings, the alignment model and the settings.
set -e
id=io.github.abhafez.QuranReader
rm -f "$HOME/.local/bin/quran-reader" \
    "$HOME/.local/share/applications/$id.desktop" \
    "$HOME/.local/share/icons/hicolor/scalable/apps/$id.svg"
if [ "$1" = "--all" ]; then
    rm -rf "$HOME/.local/share/quran-reader" "$HOME/.config/quran-reader"
fi
echo "Quran Reader is removed."
