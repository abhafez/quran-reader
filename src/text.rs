//! The text of the Quran in the riwaya each sheikh recites.

use crate::align::letters;
use serde_json::from_str;
use std::{collections::HashMap, sync::OnceLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Riwaya {
    Hafs,
    Warsh,
    Soosi,
}

type Surahs = HashMap<String, Vec<Vec<String>>>;

impl Riwaya {
    /// Guess from a folder name; Hafs unless it says otherwise.
    pub fn from_folder(name: &str) -> Self {
        let name = name.to_lowercase();
        let has = |keys: &[&str]| keys.iter().any(|k| name.contains(k));
        if has(&["warsh", "ورش"]) {
            Self::Warsh
        } else if has(&["soosi", "sousi", "susi", "السوسي"]) {
            Self::Soosi
        } else {
            Self::Hafs
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Hafs => "Hafs",
            Self::Warsh => "Warsh",
            Self::Soosi => "As-Soosi",
        }
    }

    pub fn font(self) -> &'static str {
        match self {
            Self::Hafs => "KFGQPC HAFS Uthmanic Script",
            Self::Warsh => "KFGQPC WARSH Uthmanic Script",
            Self::Soosi => "KFGQPC SOOSI Uthmanic Script",
        }
    }

    fn surahs(self) -> &'static Surahs {
        static TEXT: [OnceLock<Surahs>; 3] = [const { OnceLock::new() }; 3];
        TEXT[self as usize].get_or_init(|| {
            from_str(match self {
                Self::Hafs => include_str!("../data/text/hafs.json"),
                Self::Warsh => include_str!("../data/text/warsh.json"),
                Self::Soosi => include_str!("../data/text/soosi.json"),
            })
            .expect("bundled text is valid")
        })
    }

    /// The basmala as this riwaya spells it (An-Naml holds it in every riwaya).
    fn basmala(self) -> Vec<String> {
        let aya = self.surahs()["27"].iter().find(|a| a.len() == 8 && a[4].starts_with("بِ"));
        aya.expect("An-Naml contains the basmala")[4..].to_vec()
    }
}

pub struct Word {
    /// Index into [`Surah::ayat`].
    pub aya: usize,
    pub letters: String,
}

pub struct Aya {
    /// 0 for a basmala that is not numbered.
    pub number: usize,
    pub words: Vec<String>,
    /// Index of its first word in [`Surah::words`].
    pub first_word: usize,
}

pub struct Surah {
    pub ayat: Vec<Aya>,
    pub words: Vec<Word>,
    /// Words of an unnumbered basmala, which some recordings leave out.
    pub basmala: usize,
}

impl Surah {
    /// `number` is 1 to 114.
    pub fn load(riwaya: Riwaya, number: usize) -> Self {
        let mut numbered: Vec<_> = riwaya.surahs()[&number.to_string()].iter().cloned().zip(1..).collect();
        // It is aya 1 of Al-Fatiha in Hafs only, and At-Tawba has none.
        let basmala = !(number == 9 || number == 1 && riwaya == Riwaya::Hafs);
        if basmala {
            numbered.insert(0, (riwaya.basmala(), 0));
        }
        let mut words = Vec::new();
        let mut ayat = Vec::new();
        let opening = if basmala { 4 } else { 0 };
        for (i, (text, number)) in numbered.into_iter().enumerate() {
            let first_word = words.len();
            for w in &text {
                // "Ha Mim" and "Ain Sin Qaf" are two words at the start of Ash-Shura.
                let opens = (opening..opening + 2).contains(&words.len());
                words.push(Word { aya: i, letters: letters(w, opens) });
            }
            ayat.push(Aya { number, words: text, first_word });
        }
        Self { ayat, words, basmala: opening }
    }
}

/// The aya of `to` with the words that begin aya `aya` of `from`. Riwayat number their ayas
/// differently, and now and then differ by a word.
pub fn same_aya(from: &Surah, aya: usize, to: &Surah) -> usize {
    // Consonants that all riwayat share; alef, waw, ya and hamza vary in writing.
    let bones = |s: &Surah, w: usize| -> Option<String> {
        Some(s.words.get(w)?.letters.chars().filter(|c| !"اأإآءئؤويى".contains(*c)).collect())
    };
    let start = from.ayat[aya].first_word;
    let sought: Vec<_> = (start..start + 10).filter_map(|w| bones(from, w)).collect();
    let score = |at: usize| sought.iter().enumerate().filter(|(i, b)| bones(to, at + i).as_ref() == Some(*b)).count();
    let near = start.saturating_sub(40)..(start + 40).min(to.words.len());
    let best = near.max_by_key(|&at| (score(at), usize::MAX - at.abs_diff(start)));
    best.map_or(0, |w| to.words[w].aya)
}

pub const NAMES: [&str; 114] = [
    "الفاتحة",
    "البقرة",
    "آل عمران",
    "النساء",
    "المائدة",
    "الأنعام",
    "الأعراف",
    "الأنفال",
    "التوبة",
    "يونس",
    "هود",
    "يوسف",
    "الرعد",
    "إبراهيم",
    "الحجر",
    "النحل",
    "الإسراء",
    "الكهف",
    "مريم",
    "طه",
    "الأنبياء",
    "الحج",
    "المؤمنون",
    "النور",
    "الفرقان",
    "الشعراء",
    "النمل",
    "القصص",
    "العنكبوت",
    "الروم",
    "لقمان",
    "السجدة",
    "الأحزاب",
    "سبأ",
    "فاطر",
    "يس",
    "الصافات",
    "ص",
    "الزمر",
    "غافر",
    "فصلت",
    "الشورى",
    "الزخرف",
    "الدخان",
    "الجاثية",
    "الأحقاف",
    "محمد",
    "الفتح",
    "الحجرات",
    "ق",
    "الذاريات",
    "الطور",
    "النجم",
    "القمر",
    "الرحمن",
    "الواقعة",
    "الحديد",
    "المجادلة",
    "الحشر",
    "الممتحنة",
    "الصف",
    "الجمعة",
    "المنافقون",
    "التغابن",
    "الطلاق",
    "التحريم",
    "الملك",
    "القلم",
    "الحاقة",
    "المعارج",
    "نوح",
    "الجن",
    "المزمل",
    "المدثر",
    "القيامة",
    "الإنسان",
    "المرسلات",
    "النبأ",
    "النازعات",
    "عبس",
    "التكوير",
    "الانفطار",
    "المطففين",
    "الانشقاق",
    "البروج",
    "الطارق",
    "الأعلى",
    "الغاشية",
    "الفجر",
    "البلد",
    "الشمس",
    "الليل",
    "الضحى",
    "الشرح",
    "التين",
    "العلق",
    "القدر",
    "البينة",
    "الزلزلة",
    "العاديات",
    "القارعة",
    "التكاثر",
    "العصر",
    "الهمزة",
    "الفيل",
    "قريش",
    "الماعون",
    "الكوثر",
    "الكافرون",
    "النصر",
    "المسد",
    "الإخلاص",
    "الفلق",
    "الناس",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_riwaya_has_its_own_numbering() {
        let ayat = |r: Riwaya| {
            (1..=114).map(|s| Surah::load(r, s).ayat.iter().filter(|a| a.number > 0).count()).sum::<usize>()
        };
        assert_eq!([Riwaya::Hafs, Riwaya::Warsh, Riwaya::Soosi].map(ayat), [6236, 6214, 6217]);
    }

    #[test]
    fn basmala_is_shown_where_it_is_recited() {
        for r in [Riwaya::Hafs, Riwaya::Warsh, Riwaya::Soosi] {
            let s = Surah::load(r, 112);
            assert_eq!((s.ayat[0].number, s.ayat[0].words.len(), s.basmala), (0, 4, 4));
            assert_eq!(s.words[0].letters, "بسم");
            assert_eq!(Surah::load(r, 9).ayat[0].number, 1);
        }
        assert_eq!(Surah::load(Riwaya::Hafs, 1).ayat[0].number, 1);
        assert_eq!(Surah::load(Riwaya::Warsh, 1).ayat[0].number, 0);
    }

    #[test]
    fn finds_the_same_aya_in_another_riwaya() {
        let [hafs, warsh] = [Riwaya::Hafs, Riwaya::Warsh].map(|r| Surah::load(r, 2));
        // Alif Lam Mim is an aya of its own in Hafs only, so Ayat al-Kursi is 255 there and 253 in Warsh.
        let kursi = hafs.ayat.iter().position(|a| a.number == 255).unwrap();
        assert_eq!(warsh.ayat[same_aya(&hafs, kursi, &warsh)].number, 253);
        for riwaya in [Riwaya::Warsh, Riwaya::Soosi] {
            for s in 1..=114 {
                let (a, b) = (Surah::load(Riwaya::Hafs, s), Surah::load(riwaya, s));
                let found: Vec<_> = (0..a.ayat.len()).map(|i| same_aya(&a, i, &b)).collect();
                assert!(found.is_sorted(), "{riwaya:?} {s}");
                assert!((0..a.ayat.len()).all(|i| same_aya(&a, i, &a) == i), "{s}");
            }
        }
    }

    #[test]
    fn every_word_has_letters_to_align() {
        for r in [Riwaya::Hafs, Riwaya::Warsh, Riwaya::Soosi] {
            for s in 1..=114 {
                assert!(Surah::load(r, s).words.iter().all(|w| !w.letters.is_empty()), "{r:?} {s}");
            }
        }
        assert_eq!(Surah::load(Riwaya::Hafs, 42).words[5].letters, "عينسينقاف");
    }
}
