//! Audio playback.

use anyhow::{Context, Result};
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player as Queue};
use std::{fs::File, io::BufReader, path::Path, time::Duration};

/// Time between a sample being handed over and being heard.
const LATENCY_MS: u32 = 80;

pub struct Player {
    sink: MixerDeviceSink,
    queue: Option<Queue>,
}

impl Player {
    pub fn new() -> Result<Self> {
        let mut sink = DeviceSinkBuilder::open_default_sink().context("opening the audio output")?;
        sink.log_on_drop(false);
        Ok(Self { sink, queue: None })
    }

    /// Load a recording, paused at `start` milliseconds.
    pub fn open(&mut self, path: &Path, start: u32) -> Result<()> {
        self.queue = None;
        let file = File::open(path).with_context(|| format!("opening {}", path.display()))?;
        let len = file.metadata()?.len();
        let source = Decoder::builder()
            .with_data(BufReader::new(file))
            .with_hint("mp3")
            .with_byte_len(len)
            .with_seekable(true)
            .with_coarse_seek(false)
            .build()
            .with_context(|| format!("reading {}", path.display()))?;
        let queue = Queue::connect_new(self.sink.mixer());
        queue.pause();
        queue.append(source);
        self.queue = Some(queue);
        if start > 0 {
            self.seek(start);
        }
        Ok(())
    }

    pub fn seek(&self, ms: u32) {
        if let Some(q) = &self.queue
            && let Err(e) = q.try_seek(Duration::from_millis(ms.into()))
        {
            eprintln!("seek failed: {e}");
        }
    }

    pub fn set_playing(&self, playing: bool) {
        if let Some(q) = &self.queue {
            if playing { q.play() } else { q.pause() }
        }
    }

    /// What is being heard right now, in milliseconds.
    pub fn position(&self) -> u32 {
        let ms = self.queue.as_ref().map_or(0, |q| q.get_pos().as_millis() as u32);
        ms.saturating_sub(LATENCY_MS)
    }

    pub fn finished(&self) -> bool {
        self.queue.as_ref().is_some_and(Queue::empty)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::Source;

    /// Seeking in variable-bitrate files must land where the word timings expect.
    /// Needs a recording: QURAN_TEST_MP3=/path/to.mp3 cargo test -- --ignored
    #[test]
    #[ignore]
    fn seeks_to_the_exact_sample() {
        let path = std::env::var("QURAN_TEST_MP3").unwrap();
        let open = || {
            let file = File::open(&path).unwrap();
            let len = file.metadata().unwrap().len();
            Decoder::builder()
                .with_data(BufReader::new(file))
                .with_byte_len(len)
                .with_seekable(true)
                .with_coarse_seek(false)
                .build()
                .unwrap()
        };
        let mut linear = open();
        let per_second = linear.sample_rate().get() as usize * linear.channels().get() as usize;
        let at = 200 * per_second;
        let reference: Vec<f32> = linear.by_ref().skip(at - per_second).take(3 * per_second).collect();
        let mut sought = open();
        sought.try_seek(Duration::from_secs(200)).unwrap();
        let got: Vec<f32> = sought.take(per_second).collect();
        let error =
            |shift: usize| reference[shift..].iter().zip(&got).step_by(7).map(|(a, b)| (a - b).abs()).sum::<f32>();
        let best = (0..2 * per_second).step_by(2).min_by(|a, b| error(*a).total_cmp(&error(*b))).unwrap();
        let off_ms = (best as f64 - per_second as f64) * 1000.0 / per_second as f64;
        assert!(off_ms.abs() < 60.0, "landed {off_ms:.0} ms away");
    }
}
