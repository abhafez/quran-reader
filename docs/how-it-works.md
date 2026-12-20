# How it works

```mermaid
flowchart LR
    MP3 --> ffmpeg[ffmpeg<br>16 kHz mono] --> model[Arabic speech model<br>a letter every 20 ms]
    text[Quran text in the<br>sheikh's riwaya] --> search[Alignment search]
    model --> search --> marks[When each word starts]
    marks --> saved[(Saved timings)]
    marks --> screen[Reading screen]
    MP3 --> player[Player] --> screen
```

## Timing the words

The text is known, so nothing has to be recognised, only matched. This is *forced alignment*.

1. A wav2vec2 model (`model.int8.onnx`, run with ONNX Runtime) reads ten seconds of audio at a time and gives
   the probability of every Arabic letter for each 20 ms frame.
2. `text.rs` and `align.rs` turn the mushaf spelling into the letters the model knows. For example,
   `ٱلصَّلَوٰةَ` becomes `الصلاة`, and an opening `الٓمٓ` is spelled out as it is recited.
3. A Viterbi search finds the likeliest path of those letters through the frames. Each word's first frame
   is its mark.

The search allows for how the Quran is recited:

- **Repeats.** A reciter may go back to pick up a phrase again. The path can jump back up to 40 words.
- **Openings.** A recording may begin with the isti'adha, the basmala or neither.
- **Long recordings.** Only the neighbourhood of the best path is searched, and frames older than two
  minutes are settled, so memory stays bounded.

The marks for the first words are ready after a few seconds, and playback starts as soon as five seconds are
covered beyond the starting point.

## Starting at any aya

Timing a two-hour surah up to aya 255 would take too long, so `Aligner::locate` looks for it directly:

1. Guess where the aya is from its share of the surah's letters.
2. Listen there, and match what is heard against the *whole* surah at once. Keep listening until one place is
   clearly likelier than any other, which matters where ayas share their wording.
3. Use the place found to make a better guess, until the aya is in reach.

Timing then runs from there to the end, and goes back for the beginning afterwards. If the text soon stops
fitting the audio, the place was wrong and timing starts over from the beginning of the surah.

## Keeping your place between sheikhs

Riwayat number their ayas differently: Ayat al-Kursi is 2:255 in Hafs and 2:253 in Warsh. `text::same_aya`
finds the aya by its words, comparing only the consonants that all riwayat write the same way.

## How accurate is it?

Measured on one library of recordings:

| Check | Result |
| --- | --- |
| Word starts in Al-Mulk against Quran.com, Alafasy | median 30 ms apart, 90% within 150 ms |
| The same, for a Minshawi recording | median 32 ms apart, 90% within 450 ms |
| Finding ayas in the middle of timed recordings | 109 tries in 11 recordings, none in a wrong place, median 5 s each |
| Timing from the middle against timing from the start (Al-Mulk, Alafasy) | 99% of words within 100 ms |

The offset between the two sources was fitted per aya in the first two rows. Run the third check on your own
timed recordings with `cargo test --release finds_ayas -- --ignored --nocapture`.

## The code

| File | What it does |
| --- | --- |
| `src/main.rs` | Entry point and the `prepare` command |
| `src/app.rs` | Picker window; ties playback, timing and the reading screen together |
| `src/display.rs` | The reading screen |
| `src/align.rs` | The model, the alignment search and finding an aya |
| `src/timings.rs` | Background worker and saved timings |
| `src/text.rs` | Text of each riwaya, and matching ayas between them |
| `src/library.rs` | Reads the folder of recordings |
| `src/player.rs` | Audio |
| `src/hotkeys.rs` | Global hotkeys through KDE's D-Bus service |
| `src/settings.rs` | What is remembered between runs |
| `tools/fetch_data.py` | Rebuilds `data/text` from its sources |

## Where it keeps things

| Path | Contents |
| --- | --- |
| `~/.config/quran-reader/settings.json` | Recordings folder, reading screen, last place |
| `~/.local/share/quran-reader/timings` | Word timings, one file per surah; safe to delete |
| `~/.local/share/quran-reader/model` | The alignment model |
| `~/.local/share/quran-reader/fonts` | The mushaf fonts |
