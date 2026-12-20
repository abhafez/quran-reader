//! Word timings for recordings: worked out once in the background, then kept on disk.

use crate::{
    align::{Aligner, Goal, Mark, Span},
    library::Reciter,
    text::Surah,
};
use anyhow::Result;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex},
    time::UNIX_EPOCH,
};

/// Raise when the text or the aligner changes enough to redo saved timings.
const VERSION: u64 = 1;

const ISTIADHA: [&str; 5] = ["أعوذ", "بالله", "من", "الشيطان", "الرجيم"];

#[derive(Clone)]
pub struct Target {
    pub reciter: Reciter,
    pub surah: usize,
}

impl Target {
    pub fn same(&self, other: &Self) -> bool {
        self.surah == other.surah && self.reciter.id == other.reciter.id
    }
}

/// Where timing should begin. Whatever comes before is timed afterwards.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum From {
    Beginning,
    /// Index into [`Surah::ayat`].
    Aya(usize),
    Ms(u32),
}

#[derive(Clone)]
struct Work {
    target: Target,
    from: From,
}

impl Work {
    fn same(&self, other: &Self) -> bool {
        self.from == other.from && self.target.same(&other.target)
    }
}

pub enum Event {
    Marks { marks: Vec<Mark>, covered: u32 },
    Failed(String),
}

pub struct Update {
    pub job: u64,
    pub event: Event,
}

/// What the background thread should be working on.
#[derive(Default)]
struct Wanted {
    /// The surah on screen and its job number, with whether its timings were delivered.
    shown: Option<(u64, Work, bool)>,
    /// The surah likely to follow, prepared once `shown` is done.
    next: Option<Work>,
    jobs: u64,
}

impl Wanted {
    fn pending(&self) -> Option<Work> {
        match &self.shown {
            Some((_, work, false)) => Some(work.clone()),
            _ => self.next.clone(),
        }
    }

    /// The job number if `work` is on screen. It may have become so while being prepared.
    fn job(&self, work: &Work) -> Option<u64> {
        self.shown.as_ref().filter(|(_, shown, done)| !done && shown.same(work)).map(|(job, ..)| *job)
    }

    fn finish(&mut self, work: &Work) {
        if let Some((_, shown, done)) = &mut self.shown
            && shown.same(work)
        {
            *done = true;
        }
        if self.next.as_ref().is_some_and(|next| next.same(work)) {
            self.next = None;
        }
    }
}

/// Background thread that times one recording at a time.
pub struct Worker {
    wanted: Arc<(Mutex<Wanted>, Condvar)>,
}

impl Worker {
    pub fn start(updates: async_channel::Sender<Update>) -> Self {
        let wanted = Arc::new((Mutex::new(Wanted::default()), Condvar::new()));
        let shared = wanted.clone();
        std::thread::spawn(move || {
            // Let everything else on the computer go first. Linux applies this per thread.
            unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, 10) };
            let (lock, changed) = &*shared;
            let mut aligner = None;
            loop {
                let mut guard = lock.lock().unwrap();
                let work = loop {
                    if let Some(work) = guard.pending() {
                        break work;
                    }
                    // The model takes most of a gigabyte, so keep it only while it is in use.
                    if aligner.take().is_some() {
                        unsafe { libc::malloc_trim(0) };
                    }
                    guard = changed.wait(guard).unwrap();
                };
                drop(guard);

                let stale = || !lock.lock().unwrap().pending().is_some_and(|w| w.same(&work));
                let tell = |event| {
                    let job = lock.lock().unwrap().job(&work);
                    if let Some(job) = job {
                        let _ = updates.send_blocking(Update { job, event });
                    }
                };
                let result = time_words(&mut aligner, 1, &work.target, work.from, &stale, |marks, covered| {
                    tell(Event::Marks { marks: marks.to_vec(), covered });
                });
                if stale() {
                    continue;
                }
                if let Err(e) = result {
                    tell(Event::Failed(format!("{e:#}")));
                }
                lock.lock().unwrap().finish(&work);
            }
        });
        Self { wanted }
    }

    /// Time the surah on screen, dropping any other work. Returns the job's number.
    pub fn show(&self, target: Target, from: From) -> u64 {
        let mut wanted = self.wanted.0.lock().unwrap();
        wanted.jobs += 1;
        let job = wanted.jobs;
        wanted.shown = Some((job, Work { target, from }, false));
        wanted.next = None;
        self.wanted.1.notify_one();
        job
    }

    /// Time a surah ahead of its turn.
    pub fn prepare(&self, target: Target) {
        self.wanted.0.lock().unwrap().next = Some(Work { target, from: From::Beginning });
        self.wanted.1.notify_one();
    }
}

/// Load saved timings or work them out. `report` gets the marks so far and the milliseconds
/// they cover, which is `u32::MAX` once complete.
pub fn time_words(
    aligner: &mut Option<Aligner>,
    workers: usize,
    target: &Target,
    from: From,
    cancelled: &(dyn Fn() -> bool + Sync),
    mut report: impl FnMut(&[Mark], u32),
) -> Result<()> {
    let Some(audio) = &target.reciter.files[target.surah - 1] else { return Ok(()) };
    let surah = Surah::load(target.reciter.riwaya, target.surah);
    let saved = saved_path(&target.reciter.id, target.surah);
    let stamp = stamp(audio)?;
    if let Some(marks) = read(&saved, stamp, surah.words.len()) {
        report(&marks, u32::MAX);
        return Ok(());
    }
    if aligner.is_none() {
        *aligner = Some(Aligner::new(workers)?);
    }
    // The isti'adha is recited but is not part of the text, so it is found and then dropped.
    let hidden = ISTIADHA.len();
    let words: Vec<_> =
        ISTIADHA.iter().map(|w| w.to_string()).chain(surah.words.iter().map(|w| w.letters.clone())).collect();
    let shown = |marks: &[Mark]| -> Vec<Mark> {
        marks.iter().filter_map(|m| Some(Mark { word: m.word.checked_sub(hidden)?, ms: m.ms })).collect()
    };
    let entries = [hidden, hidden + surah.basmala];
    let aligner = aligner.as_mut().unwrap();
    let goal = match from {
        From::Beginning => None,
        From::Aya(aya) => Some(Goal::Word(hidden + surah.ayat[aya].first_word)),
        From::Ms(ms) => Some(Goal::Ms(ms)),
    };
    // Start near the goal, then go back for the part before it.
    let mut from_goal = |goal| -> Result<Option<Vec<Mark>>> {
        let start = aligner.locate(audio, &words, &weights(&words), goal, cancelled)?;
        if start.word <= hidden + surah.basmala {
            return Ok(None);
        }
        let (before, after) = words.split_at(start.word);
        let renumber = |marks: &[Mark]| -> Vec<Mark> {
            marks.iter().map(|m| Mark { word: m.word + start.word, ms: m.ms }).collect()
        };
        let rest = Span { from: start.ms.saturating_sub(200), to: None };
        let tail = aligner.run(audio, rest, true, after, &[], cancelled, |marks, covered| {
            report(&shown(&renumber(marks)), covered)
        })?;
        let tail = renumber(&tail);
        report(&shown(&tail), u32::MAX);
        let head = Span { from: 0, to: Some(rest.from) };
        let mut marks = aligner.run(audio, head, true, before, &entries, cancelled, |_, _| {})?;
        marks.extend(tail);
        Ok(Some(marks))
    };
    let pieced = match goal.map(&mut from_goal) {
        Some(Err(e)) if cancelled() => return Err(e),
        Some(Err(e)) => {
            eprintln!("{} {}: {e:#}; starting over", target.reciter.name, target.surah);
            None
        }
        Some(Ok(marks)) => marks,
        None => None,
    };
    let marks = match pieced {
        Some(marks) => marks,
        None => {
            if goal.is_some() {
                // Take back what was reported from a wrong place.
                report(&[], 0);
            }
            aligner.run(audio, Span::default(), false, &words, &entries, cancelled, |marks, covered| {
                report(&shown(marks), covered)
            })?
        }
    };
    let marks = shown(&marks);
    let pairs: Vec<_> = marks.iter().map(|m| (m.word as u32, m.ms)).collect();
    std::fs::create_dir_all(saved.parent().unwrap())?;
    let partial = saved.with_extension("tmp");
    std::fs::write(&partial, serde_json::to_vec(&(stamp, pairs))?)?;
    std::fs::rename(partial, saved)?;
    report(&marks, u32::MAX);
    Ok(())
}

/// The share of a recording to expect before each word, judging by the number of letters.
fn weights(words: &[String]) -> Vec<f32> {
    let total: usize = words.iter().map(|w| w.chars().count()).sum();
    let mut so_far = 0;
    let before = words.iter().map(|w| {
        so_far += w.chars().count();
        so_far as f32 / total as f32
    });
    std::iter::once(0.0).chain(before).collect()
}

fn saved_path(reciter: &str, surah: usize) -> PathBuf {
    crate::data_home().join("timings").join(reciter).join(format!("{surah:03}.json"))
}

/// Identifies a recording, so replacing the file redoes its timings.
fn stamp(audio: &Path) -> Result<(u64, u64, u64)> {
    let meta = std::fs::metadata(audio)?;
    let modified = meta.modified()?.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    Ok((VERSION, meta.len(), modified))
}

fn read(path: &Path, stamp: (u64, u64, u64), words: usize) -> Option<Vec<Mark>> {
    let (saved, pairs): ((u64, u64, u64), Vec<(u32, u32)>) = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    let fits = saved == stamp && pairs.iter().all(|p| (p.0 as usize) < words);
    fits.then(|| pairs.into_iter().map(|(w, ms)| Mark { word: w as usize, ms }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::Riwaya;

    fn target(surah: usize) -> Work {
        let reciter = Reciter { id: "a".into(), name: "A".into(), riwaya: Riwaya::Hafs, files: vec![None; 114] };
        Work { target: Target { reciter, surah }, from: From::Beginning }
    }

    #[test]
    fn a_surah_being_prepared_keeps_going_when_it_comes_on_screen() {
        let mut wanted = Wanted { shown: Some((1, target(1), true)), next: Some(target(2)), jobs: 1 };
        assert_eq!(wanted.pending().unwrap().target.surah, 2);
        assert_eq!(wanted.job(&target(2)), None);
        wanted.shown = Some((2, target(2), false));
        wanted.next = None;
        assert_eq!(wanted.pending().unwrap().target.surah, 2);
        assert_eq!(wanted.job(&target(2)), Some(2));
        let elsewhere = Work { from: From::Aya(3), ..target(2) };
        assert_eq!(wanted.job(&elsewhere), None);
        wanted.finish(&target(2));
        assert!(wanted.pending().is_none());
    }

    #[test]
    fn the_surah_on_screen_comes_before_the_next_one() {
        let wanted = Wanted { shown: Some((3, target(5), false)), next: Some(target(6)), jobs: 3 };
        assert_eq!(wanted.pending().unwrap().target.surah, 5);
    }

    /// Looks for ayas in every recording of the library that is already timed, as if it were not.
    /// Slow: cargo test --release finds_ayas -- --ignored --nocapture
    #[test]
    #[ignore]
    fn finds_ayas_in_timed_recordings() {
        let mut aligner = Aligner::new(1).unwrap();
        let (mut tried, mut wrong) = (0, 0);
        for reciter in crate::library::scan(&crate::settings::Settings::load().library).unwrap() {
            for number in 1..=114 {
                let Some(audio) = &reciter.files[number - 1] else { continue };
                let surah = Surah::load(reciter.riwaya, number);
                let saved = saved_path(&reciter.id, number);
                let Some(truth) = read(&saved, stamp(audio).unwrap(), surah.words.len()) else { continue };
                if surah.ayat.len() < 25 {
                    continue;
                }
                let words: Vec<_> = surah.words.iter().map(|w| w.letters.clone()).collect();
                for aya in (1..surah.ayat.len()).step_by(surah.ayat.len() / 9) {
                    let (word, began) = (surah.ayat[aya].first_word, std::time::Instant::now());
                    let goal = Goal::Word(word);
                    let found = aligner.locate(audio, &words, &weights(&words), goal, &|| false).unwrap();
                    let real = truth.iter().filter(|m| m.word == found.word);
                    let off = real.map(|m| m.ms.abs_diff(found.ms)).min().unwrap_or(u32::MAX);
                    let goal_ms = truth.iter().find(|m| m.word == word).map_or(0, |m| m.ms);
                    let before = (goal_ms as f32 - found.ms as f32) / 1000.0;
                    let ok = found.word == 0 || off < 1500;
                    tried += 1;
                    wrong += !ok as usize;
                    let verdict = if ok { "ok" } else { "WRONG" };
                    let took = began.elapsed().as_secs_f32();
                    println!(
                        "{verdict} {} {number}:{aya} off {off} ms, {before:.0} s early, took {took:.1} s",
                        reciter.id
                    );
                }
            }
        }
        println!("{wrong} wrong of {tried}");
        assert!(wrong * 20 <= tried);
    }
}
