mod align;
mod app;
mod display;
mod hotkeys;
mod library;
mod player;
mod settings;
mod text;
mod timings;

use anyhow::Result;
use std::{path::PathBuf, time::Instant};

pub fn home() -> PathBuf {
    std::env::home_dir().expect("a home directory")
}

/// Where the alignment model and the saved word timings live.
pub fn data_home() -> PathBuf {
    home().join(".local/share/quran-reader")
}

/// `quran-reader prepare [sheikh] [surah]`: work out word timings ahead of time.
fn prepare(args: &[String]) -> Result<()> {
    let wanted = args.first().map(|a| a.to_lowercase()).unwrap_or_default();
    let only: Option<usize> = args.get(1).map(|a| a.parse()).transpose()?;
    let mut aligner = None;
    let workers = std::thread::available_parallelism().map_or(1, |n| (n.get() / 6).max(1));
    for reciter in library::scan(&settings::Settings::load().library)? {
        if !reciter.name.to_lowercase().contains(&wanted) {
            continue;
        }
        for surah in (1..=114).filter(|s| only.is_none_or(|o| o == *s)) {
            let (began, mut first, mut words) = (Instant::now(), None, 0);
            let target = timings::Target { reciter: reciter.clone(), surah };
            let result = timings::time_words(
                &mut aligner,
                workers,
                &target,
                timings::From::Beginning,
                &|| false,
                |marks, covered| {
                    if covered > 0 {
                        first.get_or_insert(began.elapsed());
                    }
                    words = marks.len();
                },
            );
            match result {
                Ok(()) => println!(
                    "{} {surah}: {words} words in {:.1?} (first after {:.1?})",
                    reciter.name,
                    began.elapsed(),
                    first.unwrap_or_default()
                ),
                Err(e) => eprintln!("{} {surah}: {e:#}", reciter.name),
            }
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None => {
            app::run();
            Ok(())
        }
        Some("prepare") => prepare(&args[1..]),
        Some(_) => anyhow::bail!("usage: quran-reader [prepare [sheikh] [surah]]"),
    }
}
