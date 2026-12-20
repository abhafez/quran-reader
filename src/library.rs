//! The folder of recordings: one sub-folder per sheikh, files named "018 الكهف.mp3".

use crate::text::Riwaya;
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Reciter {
    /// Folder name; identifies the sheikh in settings and saved timings.
    pub id: String,
    pub name: String,
    pub riwaya: Riwaya,
    /// Recording of each surah, index 0 being Al-Fatiha.
    pub files: Vec<Option<PathBuf>>,
}

pub fn scan(root: &Path) -> Result<Vec<Reciter>> {
    let mut reciters = Vec::new();
    let entries = std::fs::read_dir(root).with_context(|| format!("opening {}", root.display()))?;
    // The folder itself may hold one sheikh's recordings.
    for path in entries.flatten().map(|e| e.path()).chain([root.to_owned()]) {
        let Some(id) = path.file_name().and_then(|n| n.to_str()).map(str::to_owned) else { continue };
        if id.starts_with('.') || !path.is_dir() {
            continue;
        }
        let mut tracks: Vec<_> =
            std::fs::read_dir(&path).into_iter().flatten().filter_map(|e| Some(e.ok()?.path())).collect();
        tracks.sort();
        let mut files = vec![None; 114];
        for track in tracks {
            if let Some(n) = surah_number(&track) {
                files[n - 1].get_or_insert(track);
            }
        }
        if files.iter().any(Option::is_some) {
            reciters.push(Reciter { name: display_name(&id), riwaya: Riwaya::from_folder(&id), id, files });
        }
    }
    reciters.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(reciters)
}

fn surah_number(path: &Path) -> Option<usize> {
    let ext = path.extension()?.to_str()?.to_lowercase();
    let stem = path.file_stem()?.to_str()?;
    let digits: String = stem.chars().take_while(char::is_ascii_digit).collect();
    let n = digits.parse().ok()?;
    (ext == "mp3" && (1..=114).contains(&n)).then_some(n)
}

fn display_name(folder: &str) -> String {
    let name = folder.replace("(MP3_Quran)", "").replace('_', " ");
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_surah_numbers() {
        assert_eq!(surah_number(Path::new("018 الكهف.mp3")), Some(18));
        assert_eq!(surah_number(Path::new("114.MP3")), Some(114));
        assert_eq!(surah_number(Path::new("115 دعاء.mp3")), None);
        assert_eq!(surah_number(Path::new("cover.jpg")), None);
    }

    #[test]
    fn tidies_folder_names() {
        assert_eq!(display_name("Mishary_Alafasy_(MP3_Quran)"), "Mishary Alafasy");
    }
}
