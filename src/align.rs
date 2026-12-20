//! Word-level forced alignment: where in the recording is each known word recited?
//!
//! An Arabic CTC speech model turns audio into per-frame letter probabilities; a Viterbi
//! search then finds the best path of the known text through them. The path may jump back
//! to an earlier word, because reciters often go back and repeat part of an aya.
//!
//! Everything streams: timings for the start of a surah are ready seconds after opening it,
//! while the rest is still being worked out.

use anyhow::{Context, Result, anyhow, bail};
use ort::{environment::Environment, session::Session, value::TensorRef};
use std::{
    collections::{BTreeMap, HashMap},
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Mutex, OnceLock, mpsc},
};

const HOP: usize = 320;
const FRAME_MS: usize = 20;
const VOCAB: usize = 51;
const BLANK: u8 = 0;
const SPACE: usize = 4;
const MARKS: std::ops::RangeInclusive<usize> = 43..=50;
/// Marks a letter the model does not know; it matches anything.
const ANY: u8 = 255;

const WINDOW: usize = 500;
/// Extra frames given to the model on both sides of a window.
const CONTEXT: usize = 50;

/// Log-probability cost of going back to repeat an earlier word.
const REPEAT_COST: f32 = 12.0;
/// How far back, in words, a repeat may go.
const REPEAT_WORDS: usize = 40;
/// Cost per frame of treating speech as not part of the text (isti'adha, takbir).
const OUTSIDE_COST: f32 = 1.0;
/// States searched on each side of the best path (two per letter).
const BAND: usize = 1200;
/// The newest frames may still be reinterpreted as more audio arrives.
const UNSURE: usize = 150;
/// Older frames are settled for good, which bounds memory on multi-hour recordings.
const SETTLED: usize = 6000;

pub fn model_path() -> PathBuf {
    crate::data_home().join("model/model.int8.onnx")
}

/// When looking for a place in the text, listen until it is this much likelier (log-probability)
/// than any other, for at most this long.
const SURE: f32 = 12.0;
const PROBE_MS: u32 = 40_000;
/// Cost per second between where a probe matches and where it was expected. Enough to choose
/// between ayas that share their wording.
const SURPRISE_COST: f32 = 0.02;
/// How far the best path may lead a probe's repeats, as log-probability.
const PROBE_BEAM: f32 = 60.0;
/// Close enough to the goal to start timing from here.
const NEAR_MS: u32 = 20_000;
/// What the best path may lose per frame, compared with hearing freely, before the text is
/// taken to be another one. Right starts lose 0.03 to 0.24 in the first 20 seconds, wrong ones usually more than 0.3.
const LOST: f32 = 0.3;

/// The moment a word starts being recited. `word` indexes the aligned word list.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mark {
    pub word: usize,
    pub ms: u32,
}

/// A place in a recording.
#[derive(Debug, Clone, Copy)]
pub enum Goal {
    Word(usize),
    Ms(u32),
}

/// Part of a recording in milliseconds; no end means all the rest.
#[derive(Debug, Clone, Copy, Default)]
pub struct Span {
    pub from: u32,
    pub to: Option<u32>,
}

pub struct Aligner {
    sessions: Vec<Session>,
}

/// A stretch of audio for the model: `samples` starts `lead` frames before the `frames` wanted.
struct Window {
    index: usize,
    samples: Vec<f32>,
    lead: usize,
    frames: usize,
}

/// ONNX Runtime may be set up only once per process, while the model comes and goes.
fn runtime() -> Result<&'static Environment> {
    static RUNTIME: OnceLock<Environment> = OnceLock::new();
    if let Some(env) = RUNTIME.get() {
        return Ok(env);
    }
    // Without the arena the model needs a quarter less memory, at the same speed.
    let cpu = ort::ep::CPU::default().with_arena_allocator(false).build();
    let env = ort::init().with_telemetry(false).with_execution_providers([cpu]).build()?;
    Ok(RUNTIME.get_or_init(|| env))
}

impl Aligner {
    /// Each worker is one thread that times about four seconds of audio per second. The model
    /// gains little from more threads per window, at several times the CPU cost.
    pub fn new(workers: usize) -> Result<Self> {
        let path = model_path();
        if !path.exists() {
            bail!("the alignment model is missing: {}", path.display());
        }
        let env = runtime()?;
        let sessions = (0..workers)
            .map(|_| {
                Session::builder(env)
                    .and_then(|b| Ok(b.with_intra_threads(1)?.with_memory_pattern(false)?))
                    .and_then(|mut b| b.commit_from_file(&path))
                    .map_err(|e| anyhow!("loading {}: {e}", path.display()))
            })
            .collect::<Result<_>>()?;
        Ok(Self { sessions })
    }

    /// Find a word to start timing from, at or shortly before `goal`, without listening to
    /// everything before it. `weights[w]` is the share of the recording expected before word `w`.
    pub fn locate(
        &mut self,
        path: &Path,
        words: &[String],
        weights: &[f32],
        goal: Goal,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<Mark> {
        let end = duration(path)?;
        let (mut low, mut high) = (Mark { word: 0, ms: 0 }, Mark { word: words.len(), ms: end });
        let mut back = 5_000;
        for _ in 0..8 {
            let span = (high.ms.saturating_sub(low.ms)) as f32;
            let share =
                |w: usize| (weights[w] - weights[low.word]) / (weights[high.word] - weights[low.word]).max(1e-6);
            let aim = match goal {
                Goal::Word(w) => low.ms + (share(w) * span) as u32,
                Goal::Ms(ms) => ms,
            };
            if aim.saturating_sub(low.ms) < NEAR_MS || high.word < low.word + 2 {
                break;
            }
            // Listen a little before the goal, so that it falls inside.
            let from = aim.saturating_sub(back).max(low.ms);
            // Search the whole text: the goal may lie just outside what is known so far.
            let expected = |w: usize| (low.ms as f32 + share(w) * span - from as f32) / 1000.0;
            let marks = self.probe(path, from, words, expected, cancelled)?;
            if marks.len() < 2 {
                // Nothing certain here, perhaps a passage that comes twice; try earlier.
                back += 25_000;
                if back > 60_000 {
                    break;
                }
                continue;
            }
            match goal {
                Goal::Ms(ms) => {
                    low = *marks.iter().rev().find(|m| m.ms <= ms).unwrap_or(&marks[0]);
                    break;
                }
                Goal::Word(w) => {
                    // Right at the edge it could be a word cut in half.
                    if let Some(found) = marks.iter().find(|m| m.word == w && m.ms >= from + 500) {
                        return Ok(*found);
                    }
                    if marks[0].word >= w {
                        high = marks[0];
                    } else {
                        // The last word may still be cut short, so trust the one before it.
                        low = *marks[..marks.len() - 1].iter().rev().find(|m| m.word < w).unwrap_or(&marks[0]);
                    }
                }
            }
        }
        Ok(low)
    }

    /// Words heard from `from` on, which may be anywhere in `words`.
    fn probe(
        &mut self,
        path: &Path,
        from: u32,
        words: &[String],
        expected: impl Fn(usize) -> f32,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<Vec<Mark>> {
        let session = &mut self.sessions[0];
        let mut search = Search::anywhere(words, expected);
        let mut sure = false;
        std::thread::scope(|scope| {
            let (out, windows) = mpsc::sync_channel(1);
            let span = Span { from, to: Some(from + PROBE_MS) };
            let reader = scope.spawn(move || read_windows(path, span, cancelled, out));
            for window in windows {
                search.push(&infer(session, window)?);
                sure = search.lead() >= SURE && search.trace(false).len() > 2;
                if cancelled() || sure {
                    break;
                }
            }
            reader.join().expect("decoder thread panicked")
        })?;
        if cancelled() {
            bail!("cancelled");
        }
        if !sure {
            return Ok(Vec::new());
        }
        Ok(search.trace(false).into_iter().map(|(word, f)| Mark { word, ms: from + (f * FRAME_MS) as u32 }).collect())
    }

    /// Align `words` (from [`letters`]) to part of a recording, which may begin at the first word
    /// or at any of `entries`. `progress` gets every mark so far and the milliseconds covered.
    /// With `strict`, fail once it is clear that something else is being recited.
    #[allow(clippy::too_many_arguments)]
    pub fn run(
        &mut self,
        path: &Path,
        span: Span,
        strict: bool,
        words: &[String],
        entries: &[usize],
        cancelled: &(dyn Fn() -> bool + Sync),
        mut progress: impl FnMut(&[Mark], u32),
    ) -> Result<Vec<Mark>> {
        let mut search = Search::new(words, entries);
        let shift =
            |marks: Vec<Mark>| -> Vec<Mark> { marks.into_iter().map(|m| Mark { ms: m.ms + span.from, ..m }).collect() };
        std::thread::scope(|scope| -> Result<()> {
            let (jobs_tx, jobs) = mpsc::sync_channel::<Window>(1);
            let (done_tx, done) = mpsc::channel::<(usize, Result<Vec<f32>>)>();
            let reader = scope.spawn(move || read_windows(path, span, cancelled, jobs_tx));
            let jobs = std::sync::Arc::new(Mutex::new(jobs));
            for session in &mut self.sessions {
                let (jobs, done) = (jobs.clone(), done_tx.clone());
                scope.spawn(move || {
                    loop {
                        let job = jobs.lock().unwrap().recv();
                        let Ok(job) = job else { return };
                        if cancelled() || done.send((job.index, infer(session, job))).is_err() {
                            return;
                        }
                    }
                });
            }
            drop((jobs, done_tx));

            let mut waiting = BTreeMap::new();
            let mut next = 0;
            for (index, rows) in done {
                waiting.insert(index, rows?);
                while let Some(rows) = waiting.remove(&next) {
                    search.push(&rows);
                    next += 1;
                    if strict && search.lost() {
                        bail!("the recitation does not follow the text");
                    }
                    let (marks, covered) = search.marks(false);
                    progress(&shift(marks), span.from + covered);
                }
            }
            reader.join().expect("decoder thread panicked")?;
            if cancelled() {
                bail!("cancelled");
            }
            Ok(())
        })?;
        let (marks, covered) = search.marks(true);
        let marks = shift(marks);
        progress(&marks, span.from + covered);
        Ok(marks)
    }
}

/// Length of a recording in milliseconds.
fn duration(path: &Path) -> Result<u32> {
    let out = Command::new("ffprobe")
        .args(["-v", "fatal", "-show_entries", "format=duration", "-of", "csv=p=0"])
        .arg(path)
        .output()
        .context("running ffprobe")?;
    let seconds: f64 = String::from_utf8_lossy(&out.stdout).trim().parse().context("reading the recording's length")?;
    Ok((seconds * 1000.0) as u32)
}

/// Decode part of a recording to 16 kHz mono and cut it into overlapping windows.
fn read_windows(
    path: &Path,
    span: Span,
    cancelled: &(dyn Fn() -> bool + Sync),
    out: mpsc::SyncSender<Window>,
) -> Result<()> {
    let mut command = Command::new("ffmpeg");
    command.args(["-v", "fatal", "-nostdin", "-ss", &format!("{}ms", span.from), "-i"]).arg(path);
    if let Some(to) = span.to {
        command.args(["-t", &format!("{}ms", to - span.from)]);
    }
    let mut child = command
        .args(["-map", "0:a:0", "-ac", "1", "-ar", "16000", "-f", "f32le", "-"])
        .stdout(Stdio::piped())
        .spawn()
        .context("running ffmpeg")?;
    let mut pipe = child.stdout.take().unwrap();
    // `audio` holds everything from frame `base` on.
    let (mut audio, mut base, mut index, mut ended) = (Vec::<f32>::new(), 0usize, 0usize, false);
    let mut sent_all = true;
    loop {
        let first = index * WINDOW;
        let need = (first + WINDOW + CONTEXT - base) * HOP + 80;
        if audio.len() < need && !ended {
            let mut bytes = Vec::with_capacity((need - audio.len()) * 4);
            let want = bytes.capacity() as u64;
            pipe.by_ref().take(want).read_to_end(&mut bytes)?;
            ended = (bytes.len() as u64) < want;
            audio.extend(bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])));
        }
        let frames = (base + audio.len() / HOP).saturating_sub(first).min(WINDOW);
        if frames == 0 {
            break;
        }
        let samples = audio[..need.min(audio.len())].to_vec();
        if cancelled() || out.send(Window { index, samples, lead: first - base, frames }).is_err() {
            sent_all = false;
            break;
        }
        index += 1;
        let keep_from = index * WINDOW - CONTEXT;
        audio.drain(..((keep_from - base) * HOP).min(audio.len()));
        base = keep_from;
    }
    if !sent_all {
        let _ = child.kill();
        let _ = child.wait();
        return Ok(());
    }
    if !child.wait()?.success() || index == 0 {
        bail!("ffmpeg could not decode {}", path.display());
    }
    Ok(())
}

/// Log probabilities, `VOCAB` per frame, for the wanted part of a window.
fn infer(session: &mut Session, job: Window) -> Result<Vec<f32>> {
    let mut samples = job.samples;
    samples.resize(samples.len().max(8000), 0.0);
    let mean = samples.iter().sum::<f32>() / samples.len() as f32;
    let var = samples.iter().map(|s| (s - mean).powi(2)).sum::<f32>() / samples.len() as f32;
    let scale = 1.0 / (var + 1e-7).sqrt();
    samples.iter_mut().for_each(|s| *s = (*s - mean) * scale);

    let input = TensorRef::from_array_view(([1usize, samples.len()], samples.as_slice()))?;
    let outputs = session.run(ort::inputs!["input_values" => input])?;
    let (_, logits) = outputs["logits"].try_extract_tensor::<f32>()?;
    let got = logits.len() / VOCAB;
    let mut out = Vec::with_capacity(job.frames * VOCAB);
    for i in 0..job.frames {
        // The model yields one frame fewer than samples / HOP; repeat the last one.
        let at = (job.lead + i).min(got - 1) * VOCAB;
        let row = &logits[at..at + VOCAB];
        let max = row.iter().copied().fold(f32::MIN, f32::max);
        let log_sum = max + row.iter().map(|v| (v - max).exp()).sum::<f32>().ln();
        out.extend(row.iter().map(|v| v - log_sum));
    }
    Ok(out)
}

/// Spelling of the disconnected letters that open some surahs.
fn spelled_out(letters: &str) -> Option<&'static str> {
    Some(match letters {
        "الم" => "الف لام ميم",
        "المص" => "الف لام ميم صاد",
        "الر" => "الف لام را",
        "المر" => "الف لام ميم را",
        "كهيعص" => "كاف ها يا عين صاد",
        "طه" => "طا ها",
        "طسم" => "طا سين ميم",
        "طس" => "طا سين",
        "يس" => "يا سين",
        "ص" => "صاد",
        "حم" => "حا ميم",
        "عسق" => "عين سين قاف",
        "حمعسق" => "حا ميم عين سين قاف",
        "ق" => "قاف",
        "ن" => "نون",
        _ => return None,
    })
}

/// The plain letters of a word in mushaf spelling, as the model expects them.
pub fn letters(word: &str, opens_surah: bool) -> String {
    let mut out = String::new();
    for c in word.chars() {
        match c {
            'ٱ' => out.push('ا'),
            '\u{06D2}' => out.push('ي'),
            // Small alef: pronounced, but after waw/alef maqsura it replaces that letter.
            '\u{0670}' => match out.chars().last() {
                Some('ى' | 'ا') => {}
                Some('و') => {
                    out.pop();
                    out.push('ا');
                }
                _ => out.push('ا'),
            },
            '\u{0640}' => {}
            '\u{0621}'..='\u{064A}' => out.push(c),
            _ => {}
        }
    }
    if opens_surah {
        // Warsh writes the opening alef with a hamza.
        let bare: String = out.chars().map(|c| if "أإآ".contains(c) { 'ا' } else { c }).collect();
        if let Some(full) = spelled_out(&bare) {
            return full.replace(' ', "");
        }
    }
    out
}

fn letter_id(c: char) -> u8 {
    match c {
        'ء' => 6,
        'آ' => 7,
        'أ' => 8,
        'ؤ' => 9,
        'إ' => 10,
        'ئ' => 11,
        'ا' => 12,
        'ب' => 13,
        'ة' => 14,
        'ت' => 15,
        'ث' => 16,
        'ج' => 17,
        'ح' => 18,
        'خ' => 19,
        'د' => 20,
        'ذ' => 21,
        'ر' => 22,
        'ز' => 23,
        'س' => 24,
        'ش' => 25,
        'ص' => 26,
        'ض' => 27,
        'ط' => 28,
        'ظ' => 29,
        'ع' => 30,
        'غ' => 31,
        'ف' => 33,
        'ق' => 34,
        'ك' => 35,
        'ل' => 36,
        'م' => 37,
        'ن' => 38,
        'ه' => 39,
        'و' => 40,
        'ى' => 41,
        'ي' => 42,
        _ => ANY,
    }
}

const STAY: u8 = 0;
const STEP: u8 = 1;
const SKIP: u8 = 2;
const REPEAT: u8 = 3;
/// From "before the text" straight to one of the later entry words.
const ENTER: u8 = 4;

/// Streaming Viterbi search.
///
/// States: 0 is "before the text"; letter k is state 2k+1 and the pause after it 2k+2.
/// The last pause also accepts speech that follows the text.
struct Search {
    ids: Vec<u8>,
    /// First letter of each word.
    firsts: Vec<usize>,
    word_of: Vec<usize>,
    /// First-letter states of the words the recording may begin with, besides the first.
    entries: Vec<usize>,
    scores: Vec<f32>,
    next: Vec<f32>,
    lo: usize,
    hi: usize,
    best_end: Vec<(f32, usize)>,
    /// How each state was reached, per frame from `base` on, with the lowest state stored.
    rows: Vec<(usize, Vec<u8>)>,
    base: usize,
    /// Where a repeat at (frame, state) came from.
    repeats: HashMap<(usize, usize), usize>,
    settled: Vec<(usize, usize)>,
    band: usize,
    beam: f32,
    /// Accept speech after the text.
    trailing: bool,
    /// Score of the likeliest letter of every frame, whatever the text.
    free: f32,
}

impl Search {
    fn new(words: &[String], entries: &[usize]) -> Self {
        let (mut ids, mut firsts, mut word_of) = (Vec::new(), Vec::new(), Vec::new());
        for (w, word) in words.iter().enumerate() {
            firsts.push(ids.len());
            ids.extend(word.chars().map(letter_id));
            if ids.len() == firsts[w] {
                ids.push(ANY);
            }
            word_of.resize(ids.len(), w);
        }
        let states = 2 * ids.len() + 1;
        let mut scores = vec![f32::NEG_INFINITY; states];
        scores[0] = 0.0;
        Self {
            next: scores.clone(),
            best_end: vec![(f32::NEG_INFINITY, 0); words.len()],
            entries: entries.iter().map(|&w| 2 * firsts[w] + 1).collect(),
            ids,
            firsts,
            word_of,
            scores,
            lo: 0,
            hi: 0,
            rows: Vec::new(),
            base: 0,
            repeats: HashMap::new(),
            settled: Vec::new(),
            band: BAND,
            beam: f32::INFINITY,
            trailing: true,
            free: 0.0,
        }
    }

    /// A search that may begin at any letter. `expected` is when each word should come, in
    /// seconds from the start of the audio.
    fn anywhere(words: &[String], expected: impl Fn(usize) -> f32) -> Self {
        let mut search = Self::new(words, &[]);
        for s in 1..search.scores.len() {
            search.scores[s] = -SURPRISE_COST * expected(search.word_of[(s - 1) / 2]).abs();
        }
        search.hi = search.scores.len() - 1;
        search.band = search.scores.len();
        search.beam = PROBE_BEAM;
        // Otherwise silence would fit the end of the text wherever the probe is.
        search.trailing = false;
        search
    }

    /// How much likelier the best place is than any other that repeats do not explain.
    fn lead(&self) -> f32 {
        let best = self.best();
        let word = |s: usize| self.word_of[(s.max(1) - 1) / 2];
        let others = (self.lo..=self.hi).filter(|&s| word(s).abs_diff(word(best)) > REPEAT_WORDS);
        self.scores[best] - others.map(|s| self.scores[s]).fold(f32::NEG_INFINITY, f32::max)
    }

    /// Whether the best path fits the audio so badly that the text must be another.
    fn lost(&self) -> bool {
        let frames = self.base + self.rows.len();
        frames >= 1000 && (self.free - self.scores[self.best()]) / frames as f32 > LOST
    }

    fn push(&mut self, rows: &[f32]) {
        rows.as_chunks::<VOCAB>().0.iter().for_each(|row| self.frame(row));
        if self.rows.len() > 2 * SETTLED {
            let cut = self.rows.len() - SETTLED;
            let entries = self.trace(false);
            self.settled.extend(entries.into_iter().filter(|e| e.1 < self.base + cut));
            self.rows.drain(..cut);
            self.base += cut;
            let base = self.base;
            self.repeats.retain(|&(f, _), _| f >= base);
        }
    }

    fn best(&self) -> usize {
        (self.lo..=self.hi).max_by(|&a, &b| self.scores[a].total_cmp(&self.scores[b])).unwrap()
    }

    fn frame(&mut self, row: &[f32]) {
        let n = self.ids.len();
        let last_state = 2 * n;
        let frame = self.base + self.rows.len();
        let likeliest = row.iter().copied().fold(f32::MIN, f32::max);
        self.free += likeliest;
        let outside = likeliest - OUTSIDE_COST;
        // The model also writes vowel marks, which the text to align does not have.
        let pause = row[MARKS].iter().copied().fold(row[BLANK as usize], f32::max);
        let gap = pause.max(row[SPACE]);

        let best = self.best();
        let (old_lo, old_hi) = (self.lo, self.hi);
        let lo = best.saturating_sub(self.band);
        let mut hi = (old_hi + 2).min(best + self.band);
        if lo == 0 {
            hi = hi.max(self.entries.iter().copied().max().unwrap_or(0));
        }
        hi = hi.min(last_state);
        // States entering the band start out unreachable.
        if lo < old_lo {
            self.scores[lo..old_lo].fill(f32::NEG_INFINITY);
        }
        if hi > old_hi {
            self.scores[old_hi + 1..=hi].fill(f32::NEG_INFINITY);
        }
        let scores = &self.scores;
        let hopeless = scores[best] - self.beam;
        let at = |s: usize| if s < lo || s > hi { f32::NEG_INFINITY } else { scores[s] };

        // best_end[w]: the best score that has completed word w or a later one.
        let word_at = |s: usize| self.word_of[(s.max(1) - 1) / 2];
        let mut tail = (f32::NEG_INFINITY, 1);
        for w in (word_at(lo)..=word_at(hi)).rev() {
            let last = self.firsts.get(w + 1).copied().unwrap_or(n) - 1;
            for s in [2 * last + 1, 2 * last + 2] {
                if at(s) > tail.0 {
                    tail = (at(s), s);
                }
            }
            self.best_end[w] = tail;
        }

        let mut back = vec![STAY; hi - lo + 1];
        for s in lo..=hi {
            let (mut score, mut how) = (at(s), STAY);
            if s > 0 && at(s - 1) > score {
                (score, how) = (at(s - 1), STEP);
            }
            let emit = if s == 0 {
                outside
            } else if s % 2 == 1 {
                let k = (s - 1) / 2;
                if k > 0 && self.ids[k] != self.ids[k - 1] && at(s - 2) > score {
                    (score, how) = (at(s - 2), SKIP);
                }
                let w = self.word_of[k];
                if self.firsts[w] == k {
                    let (end, from) = self.best_end[w];
                    if end - REPEAT_COST > score && end > hopeless && word_at(from) - w < REPEAT_WORDS {
                        (score, how) = (end - REPEAT_COST, REPEAT);
                        self.repeats.insert((frame, s), from);
                    }
                    if at(0) > score && self.entries.contains(&s) {
                        (score, how) = (at(0), ENTER);
                    }
                }
                if self.ids[k] == ANY { outside } else { row[self.ids[k] as usize] }
            } else if s == last_state && self.trailing {
                gap.max(outside)
            } else if s == last_state || self.word_of[s / 2 - 1] != self.word_of[s / 2] {
                gap
            } else {
                pause
            };
            self.next[s] = score + emit;
            back[s - lo] = how;
        }
        self.rows.push((lo, back));
        std::mem::swap(&mut self.scores, &mut self.next);
        (self.lo, self.hi) = (lo, hi);
    }

    /// Words entered since `base`, as (word, frame), along the best path.
    fn trace(&self, finished: bool) -> Vec<(usize, usize)> {
        let end = 2 * self.ids.len();
        let reached_end = finished && self.hi == end && self.scores[end].max(self.scores[end - 1]).is_finite();
        let mut s = match reached_end {
            true if self.scores[end] >= self.scores[end - 1] => end,
            true => end - 1,
            false => self.best(),
        };
        let mut entries = Vec::new();
        for (i, (lo, back)) in self.rows.iter().enumerate().rev() {
            // Settled frames may disagree with a late change of mind; keep what was settled.
            let Some(&how) = s.checked_sub(*lo).and_then(|i| back.get(i)) else { break };
            let frame = self.base + i;
            if how != STAY && s % 2 == 1 {
                let k = (s - 1) / 2;
                if self.firsts[self.word_of[k]] == k {
                    entries.push((self.word_of[k], frame));
                }
            }
            s = match how {
                STAY => s,
                STEP => s - 1,
                SKIP => s - 2,
                REPEAT => self.repeats[&(frame, s)],
                _ => 0,
            };
        }
        entries.reverse();
        entries
    }

    /// Marks so far, and how many milliseconds of audio they cover.
    fn marks(&self, finished: bool) -> (Vec<Mark>, u32) {
        let frames = self.base + self.rows.len();
        let covered = if finished { frames } else { frames.saturating_sub(UNSURE) };
        let marks = self
            .settled
            .iter()
            .copied()
            .chain(self.trace(finished))
            .filter(|&(_, f)| f < covered || finished)
            .map(|(word, f)| Mark { word, ms: (f * FRAME_MS) as u32 })
            .collect();
        (marks, (covered * FRAME_MS) as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frames that clearly say `text`, five per letter, '.' being silence.
    fn speak(text: &str) -> Vec<f32> {
        let mut data = Vec::new();
        for c in text.chars().flat_map(|c| [c; 5]) {
            let hit = if c == '.' { BLANK } else { letter_id(c) } as usize;
            data.extend((0..VOCAB).map(|i| if i == hit { -0.01 } else { -9.0 }));
        }
        data
    }

    /// (word, position in the spoken text) for each recognised word.
    fn align(spoken: &str, text: &str, entries: &[usize]) -> Vec<(usize, u32)> {
        let words: Vec<_> = text.split(' ').map(str::to_owned).collect();
        let mut search = Search::new(&words, entries);
        search.push(&speak(spoken));
        search.marks(true).0.iter().map(|m| (m.word, m.ms / 100)).collect()
    }

    #[test]
    fn finds_each_word() {
        assert_eq!(align("..قل..هو.احد...", "قل هو احد", &[]), [(0, 2), (1, 6), (2, 9)]);
    }

    #[test]
    fn follows_a_repeated_phrase() {
        assert_eq!(
            align("قل..هو.احد..قل.هو.احد.صمد.", "قل هو احد صمد", &[]),
            [(0, 0), (1, 4), (2, 7), (0, 12), (1, 15), (2, 18), (3, 22)]
        );
    }

    #[test]
    fn ignores_speech_before_the_text() {
        assert_eq!(align("بشكت..قل.هو.", "قل هو", &[]), [(0, 6), (1, 9)]);
    }

    #[test]
    fn the_opening_may_be_missing() {
        assert_eq!(align("بسم.قل.هو.", "بسم قل هو", &[1]), [(0, 0), (1, 4), (2, 7)]);
        assert_eq!(align("..قل.هو.", "بسم قل هو", &[1]), [(1, 2), (2, 5)]);
    }

    #[test]
    fn a_probe_finds_its_place() {
        let words: Vec<_> = "بسم قل هو احد صمد لم يلد ولم قل هو كفوا".split(' ').map(str::to_owned).collect();
        let heard = |spoken: &str, at: usize| {
            let mut search = Search::anywhere(&words, |w| (w as f32 - at as f32) * 30.0);
            search.push(&speak(spoken));
            search.trace(false).iter().map(|e| e.0).collect::<Vec<_>>()
        };
        assert_eq!(heard("مد.لم.يلد.ولم", 0), [5, 6, 7]);
        // The same words come twice; the likelier place wins.
        assert_eq!(heard(".قل.هو.", 1), [1, 2]);
        assert_eq!(heard(".قل.هو.", 8), [8, 9]);
    }

    #[test]
    fn notices_another_text() {
        let words: Vec<_> = "قل هو احد ".repeat(40).split_whitespace().map(str::to_owned).collect();
        let lost = |spoken: &str| {
            let mut search = Search::new(&words, &[]);
            search.push(&speak(&spoken.repeat(40)));
            search.lost()
        };
        assert!(!lost("قل.هو.احد."));
        assert!(lost("بشكت.ظن.فس."));
    }

    #[test]
    fn settling_old_frames_keeps_every_word() {
        let text = "قل هو احد صمد ".repeat(200);
        let spoken = text.replace(' ', "....");
        let marks = align(&spoken, text.trim(), &[]);
        assert!(spoken.chars().count() * 5 > 2 * SETTLED);
        assert_eq!(marks.iter().map(|m| m.0).collect::<Vec<_>>(), (0..800).collect::<Vec<_>>());
    }

    #[test]
    fn normalizes_mushaf_spelling() {
        assert_eq!(letters("ٱلۡكِتَٰبَ", false), "الكتاب");
        assert_eq!(letters("ٱلصَّلَوٰةَ", false), "الصلاة");
        assert_eq!(letters("عَلَىٰ", false), "على");
        assert_eq!(letters("الٓمٓ", true), "الفلامميم");
        assert_eq!(letters("أَلَٓمِّٓۖ", true), "الفلامميم");
        assert_eq!(letters("كٓه۪يعٓصٓۚ", true), "كافهاياعينصاد");
    }
}
