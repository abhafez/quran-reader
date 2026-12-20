# Setup guide

[العربية](setup.ar.md) · [Back to the README](../README.md)

From nothing to the first recitation. Allow a few minutes for building and for a 356 MB download.

## 1. Check your system

| You need | Why |
| --- | --- |
| Linux, 64-bit | The only system it has been built on |
| Pango 1.56 or newer | Draws the mushaf fonts |
| Rust 1.92 or newer | Builds the app |
| About 1 GB of free memory and 3 GB of disk | Building, and timing the words |
| A second monitor | Recommended. With one monitor the ayas open in a window instead |
| KDE Plasma | Only for the global hotkeys |

Windows and macOS are not supported.

## 2. Install what it is built with

**Arch, CachyOS, Manjaro**

```sh
sudo pacman -S --needed base-devel git rust gtk4 ffmpeg alsa-lib curl
```

**Fedora**

```sh
sudo dnf install git gcc-c++ rust cargo gtk4-devel alsa-lib-devel openssl-devel ffmpeg-free curl
```

**Ubuntu, Debian**

```sh
sudo apt install git build-essential pkg-config cargo libgtk-4-dev libasound2-dev libssl-dev ffmpeg curl
```

Check the two versions that matter:

```sh
pkg-config --modversion pango   # 1.56 or newer
cargo --version                 # 1.92 or newer
```

If only Rust is too old, install the current one from [rustup.rs](https://rustup.rs). If Pango is too old,
you need a newer release of your system.

These commands were tried in December 2026 on clean copies of Arch, Fedora 45 and Ubuntu 26.04: the app builds,
installs and times a surah on all three. The window itself has only been used on CachyOS with KDE Plasma. Debian has
not been tried.

## 3. Install the app

```sh
git clone https://github.com/abhafez/quran-reader.git
cd quran-reader
./install.sh
```

It asks for no password and installs only into your home folder. When it says *Done*, **Quran Reader** is in
your app menu:

<img src="../assets/icon.svg" width="96" alt="The Quran Reader icon: an open mushaf with one word in gold">

## 4. Prepare your recordings

Make one folder per sheikh. Each surah is one MP3 whose name starts with its number:

```
Quraan/
├── Mishary Alafasy/
│   ├── 001.mp3
│   ├── 002 البقرة.mp3
│   └── …
└── Mahmoud Khalil Al-Hussary (warsh)/
    └── …
```

Add `warsh` or `soosi` to the folder name if the sheikh recites in that riwaya.

## 5. Choose the folder

Open the app and click **Choose folder…**. Select the folder that *contains* the sheikhs, then click
**Select**. It is remembered for next time.

![The folder dialog with the Quraan folder selected](images/setup-folder.png)

## 6. Start a recitation

Click a sheikh, then a surah. To begin further on, click an aya or type its number and press Enter.

![The picker with a sheikh, a surah and an aya selected](images/picker.png)

The first time you open a surah, the app needs a few seconds to find the words. After that it is immediate.

## 7. Choose the reading screen

The ayas go to the monitor that the picker is not on. If that is the wrong one, change **Show on**.

![The picker on one screen and the ayas on the other](images/two-screens.png)

## 8. Try the hotkeys (KDE Plasma)

<kbd>Meta</kbd>+<kbd>Ctrl</kbd>+<kbd>Space</kbd> pauses and resumes from any app. To change the keys, open
**System Settings → Keyboard → Shortcuts** and look for *Quran Reader*.

## Update

```sh
cd quran-reader
git pull
./install.sh
```

Your settings and word timings are kept.

## Remove

```sh
./uninstall.sh         # the app only
./uninstall.sh --all   # also the word timings, the model and the settings
```

Your recordings are never touched.

## If something goes wrong

| What you see | What to do |
| --- | --- |
| `Please install … first` | Install the named tool with the command in step 2 |
| `rustc … is not supported` while building | Rust is too old; use [rustup.rs](https://rustup.rs) |
| `pango … is required` or `version '>= 1.56'` while building | Pango is too old; you need a newer system release |
| `Could not find directory of OpenSSL installation` | Install `openssl-devel` (Fedora) or `libssl-dev` (Ubuntu, Debian) |
| *No recordings found* | Select the folder that contains the sheikhs, and check that file names start with the surah number |
| *the alignment model is missing* | Run `./install.sh` again |
| *Already used by another app* | Choose other keys, as in step 8 |
| A hotkey does nothing and no message appears | Another shortcut may include it. Alt+Space, for example, is often the keyboard layout switch |
| The wrong text is shown | Put the riwaya in the folder name, as in step 4 |

Still stuck? [Open an issue](https://github.com/abhafez/quran-reader/issues/new/choose).
