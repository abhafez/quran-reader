<div align="center">

<img src="assets/icon.svg" width="128" alt="">

# Quran Reader

**Listen to your own Quran recordings and follow every word, full-screen, on a second monitor.**

[العربية](README.ar.md) · [Setup guide](docs/setup.md) · [How it works](docs/how-it-works.md) · [Contributing](CONTRIBUTING.md)

![Al-Mulk being recited, each word turning gold as it is heard](docs/images/reading.gif)

</div>

Point it at a folder of MP3s. It shows the aya being recited on your second screen and colours each word
at the moment the sheikh says it. No timing files are needed: a speech model works out the timing on your
own computer, for any reciter, while you listen.

## Features

- **Word by word.** The word being recited is gold, the words before it are white and the rest are dimmed.
  It follows the reciter when he goes back to repeat part of an aya.
- **Start at any aya**, even in a long surah that has never been opened before.
- **Change the sheikh, keep your place.** Click another sheikh and the recitation goes on from the same aya.
- **Three riwayat:** Hafs, Warsh and As-Soosi, each with its own text, font and aya numbering. Your place
  is kept between them too.
- **Global hotkeys** on KDE Plasma, so you can pause from any app.
- **Light and private.** Playing a surah that is already timed takes about 2% of one CPU core on our test
  machine. Nothing leaves your computer.

![The picker on one screen and the ayas on the other](docs/images/two-screens.png)

## Install

For Linux. On Arch, CachyOS or Manjaro:

```sh
sudo pacman -S --needed base-devel git rust gtk4 ffmpeg alsa-lib curl
git clone https://github.com/abhafez/quran-reader.git
cd quran-reader
./install.sh
```

This builds the app, adds it to your app menu and downloads the alignment model once (356 MB).

**[The setup guide](docs/setup.md)** has the commands for Fedora, Ubuntu and Debian, pictures of every step,
and how to update, remove and troubleshoot.

## Use

1. Open **Quran Reader** and click **Choose folder…** to select your recordings. It starts with `~/Quraan`.
2. Click a sheikh, then a surah. It plays from the beginning and goes on to the next surah when it ends.
3. To start somewhere else, click an aya, or type its number and press Enter.
4. Pick the reading screen under **Show on**. Escape closes the reading screen.

| Hotkey | Action |
| --- | --- |
| <kbd>Meta</kbd>+<kbd>Ctrl</kbd>+<kbd>Space</kbd> | Pause or resume |
| <kbd>Meta</kbd>+<kbd>Alt</kbd>+<kbd>N</kbd> | Next aya |
| <kbd>Meta</kbd>+<kbd>Alt</kbd>+<kbd>B</kbd> | Previous aya |

Change them in System Settings, Shortcuts, Quran Reader. On other desktops the app works without hotkeys.

## Your recordings

One folder per sheikh, one MP3 per surah, with the surah number first in the file name:

```
Quraan/
├── Mishary_Alafasy/
│   ├── 001 الفاتحة.mp3
│   ├── 002.mp3
│   └── …
└── Mahmoud_Khalil_Al-Hussary_(warsh)/
    └── …
```

Put `warsh` or `soosi` (or `ورش`, `السوسي`) in the folder name for those riwayat. Everything else is read
as Hafs. Missing surahs are fine, and your files are never changed.

## The first time you open a surah

The words are timed while you listen, about four times faster than the recitation, on one low-priority CPU
thread and with about 1 GB of memory at the peak. Starting from the beginning takes a few seconds. Starting
in the middle usually takes 5 to 15 seconds, and longer for slow mujawwad recitations. The result is saved,
so the next time is immediate.

To prepare a sheikh ahead of time:

```sh
quran-reader prepare alafasy        # every surah, using several threads
quran-reader prepare alafasy 18     # one surah
```

## Good to know

- Only three riwayat are included. A recording in another riwaya will be shown with the Hafs text.
- The timing comes from a model, so a word can be off now and then.
  [How it works](docs/how-it-works.md) has measurements.
- If a recording stops early, the app says so when you ask for an aya that is not in it.

Found a mistake in the Quran text? Please [open an issue](https://github.com/abhafez/quran-reader/issues)
right away.

## Licence

The code, documentation and icon are open source under the [MIT licence](LICENSE).

The mushaf fonts are not open source: they belong to the King Fahd Glorious Quran Printing Complex, which allows
free use, copying and distribution but not selling or modifying them. The Quran text and the alignment model also
have their own sources and terms. [THIRD_PARTY.md](THIRD_PARTY.md) lists everything. No recordings are included.
