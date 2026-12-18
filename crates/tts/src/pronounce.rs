//! The pronunciation dictionary: say a word differently from its spelling,
//! while captions keep the real word. Entries come from
//! `<home>/pronunciations.toml` and from a project's `pronunciations` list.

use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;

use clipcut_core::PronunciationEntry;
use regex::Regex;

use crate::normalize::{CLAUSE_PUNCT, SpokenWord};

/// The file name in ClipCut's home directory.
pub const FILE_NAME: &str = "pronunciations.toml";

/// Entries indexed for whole-word matching. Longer phrases win over the
/// single words they contain.
#[derive(Debug, Clone, Default)]
pub struct Dictionary {
    by_words: HashMap<String, Vec<PronunciationEntry>>,
    longest: usize,
}

impl Dictionary {
    pub fn new(entries: &[PronunciationEntry]) -> Self {
        let mut dict = Dictionary::default();
        for entry in entries {
            let n = entry.words().count();
            let key = match_key(entry.words().next().unwrap_or_default());
            let list = dict.by_words.entry(key).or_default();
            if !list.iter().any(|e| e.word == entry.word) {
                list.push(entry.clone());
            }
            dict.longest = dict.longest.max(n);
        }
        dict
    }

    /// Read `<home>/pronunciations.toml`. A missing file is an empty
    /// dictionary; an entry that cannot be read is skipped and reported.
    pub fn load(home: &Path) -> (Self, Vec<String>) {
        let path = home.join(FILE_NAME);
        let Ok(text) = std::fs::read_to_string(&path) else {
            return (Self::default(), Vec::new());
        };
        Self::parse(&text)
    }

    /// Parse the file's TOML: a table per word, holding `say` or `ipa` and an
    /// optional `case_sensitive`.
    pub fn parse(text: &str) -> (Self, Vec<String>) {
        let mut entries = Vec::new();
        let mut warnings = Vec::new();
        match toml::from_str::<toml::Value>(text) {
            Ok(toml::Value::Table(tables)) => {
                for (word, value) in &tables {
                    let toml::Value::Table(table) = value else {
                        warnings.push(format!("[{word}] is not a pronunciation table"));
                        continue;
                    };
                    let get = |k: &str| table.get(k).and_then(|v| v.as_str()).map(str::to_string);
                    let case_sensitive = table
                        .get("case_sensitive")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    let entry = PronunciationEntry {
                        word: word.clone(),
                        say: get("say"),
                        ipa: get("ipa"),
                        case_sensitive,
                    };
                    match clipcut_core::validate_pronunciation(&entry) {
                        Ok(e) => entries.push(e),
                        Err(e) => warnings.push(format!("[{word}]: {e}")),
                    }
                }
            }
            _ => warnings.push("pronunciations.toml is not a list of [word] tables".into()),
        }
        (Self::new(&entries), warnings)
    }

    pub fn is_empty(&self) -> bool {
        self.by_words.is_empty()
    }

    /// Every entry, in no particular order.
    pub fn entries(&self) -> impl Iterator<Item = &PronunciationEntry> {
        self.by_words.values().flatten()
    }

    pub fn len(&self) -> usize {
        self.by_words.values().map(Vec::len).sum()
    }

    /// The entry for exactly this written word (or phrase), if any.
    pub fn get(&self, written: &str) -> Option<&PronunciationEntry> {
        let key = word_key(written)?;
        self.lookup(std::slice::from_ref(&key), 0).map(|(_, e)| e)
    }

    /// A project's entries on top of the global ones; the project's word wins.
    pub fn overlay(&self, project: &[PronunciationEntry]) -> Dictionary {
        let mut entries: Vec<PronunciationEntry> = self
            .by_words
            .values()
            .flatten()
            .filter(|g| project.iter().all(|p| p.word != g.word))
            .cloned()
            .collect();
        entries.extend_from_slice(project);
        Dictionary::new(&entries)
    }

    fn lookup(&self, words: &[String], start: usize) -> Option<(usize, &PronunciationEntry)> {
        let candidates = self.by_words.get(&words[start].to_lowercase())?;
        candidates
            .iter()
            .filter(|e| e.words().count() > 0 && start + e.words().count() <= words.len())
            .filter(|e| {
                let wanted: Vec<&str> = e.words().collect();
                words[start..start + wanted.len()]
                    .iter()
                    .zip(wanted)
                    .all(|(have, w)| {
                        if e.case_sensitive {
                            have == w
                        } else {
                            have.to_lowercase() == w.to_lowercase()
                        }
                    })
            })
            .max_by_key(|e| e.words().count())
            .map(|e| (e.words().count(), e))
    }

    /// Respell the spoken text of `words`. A matched word, or a matched phrase
    /// joined into one, is spoken as `say` while its `original` (what the
    /// captions show) keeps the written form. Phoneme entries are left to
    /// [`Self::phonemes`].
    pub fn apply(&self, words: Vec<SpokenWord>) -> Vec<SpokenWord> {
        if self.is_empty() {
            return words;
        }
        let keys: Vec<String> = words
            .iter()
            .map(|w| word_key(&w.original).unwrap_or_default())
            .collect();
        let mut out = Vec::with_capacity(words.len());
        let mut i = 0;
        while i < words.len() {
            if !keys[i].is_empty()
                && let Some((n, entry)) = self.lookup(&keys, i)
                && let Some(say) = &entry.say
            {
                let last = i + n - 1;
                let original = words[i..=last]
                    .iter()
                    .map(|w| w.original.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                out.push(SpokenWord {
                    original,
                    spoken: say.clone(),
                    punct: words[last].punct,
                });
                i += n;
                continue;
            }
            out.push(words[i].clone());
            i += 1;
        }
        out
    }

    /// The phonemes to use instead of espeak's for this written word.
    pub fn phonemes(&self, original: &str) -> Option<&str> {
        let key = word_key(original)?;
        self.lookup(std::slice::from_ref(&key), 0)
            .and_then(|(_, e)| e.ipa.as_deref())
    }
}

/// The matching key of a written phrase: lower-cased when it is case-blind.
/// Keys that differ only by case coexist, so lookups check both spellings.
fn match_key(words: &str) -> String {
    words.to_lowercase()
}

/// A token's letters without edge punctuation ("Kokoro," -> "kokoro"), or
/// `None` when it has none.
fn word_key(original: &str) -> Option<String> {
    static KEY: OnceLock<Regex> = OnceLock::new();
    let re = KEY.get_or_init(|| Regex::new(r"[\p{L}\p{N}'’]+(?:[.-][\p{L}\p{N}'’]+)*").unwrap());
    let all: Vec<Option<&str>> = original
        .split_whitespace()
        .map(|t| {
            re.find(t)
                .filter(|m| {
                    // The match must be the token's core, not a quote or bracket.
                    let lead = &t[..m.start()];
                    let trail = &t[m.end()..];
                    lead.chars().all(is_edge_punct) && trail.chars().all(is_edge_punct)
                })
                .map(|m| m.as_str())
        })
        .collect();
    if all.is_empty() || all.iter().any(Option::is_none) {
        return None;
    }
    Some(
        all.into_iter()
            .map(|m| m.unwrap_or_default())
            .collect::<Vec<_>>()
            .join(" "),
    )
}

fn is_edge_punct(c: char) -> bool {
    c.is_whitespace()
        || CLAUSE_PUNCT.contains(&c)
        || matches!(
            c,
            '"' | '\'' | '(' | ')' | '[' | ']' | '{' | '}' | '*' | '_' | '~' | '—'
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(word: &str, say: &str) -> PronunciationEntry {
        PronunciationEntry {
            word: word.into(),
            say: Some(say.into()),
            ipa: None,
            case_sensitive: false,
        }
    }

    fn spoken(text: &str, dict: &Dictionary) -> Vec<SpokenWord> {
        dict.apply(crate::normalize::normalize_words(text))
    }

    #[test]
    fn respells_a_word_and_keeps_the_captions() {
        let dict = Dictionary::new(&[entry("Kokoro", "Koh-KOR-oh")]);
        let w = spoken("Kokoro reads this.", &dict);
        assert_eq!(w[0].original, "Kokoro");
        assert_eq!(w[0].spoken, "Koh-KOR-oh");
        assert_eq!(w[0].punct, None);
        assert_eq!(w[1].original, "reads");
        assert_eq!(w[2].punct, Some('.'));
    }

    #[test]
    fn ignores_case_unless_the_entry_says_otherwise() {
        let dict = Dictionary::new(&[entry("Kokoro", "Koh-KOR-oh")]);
        let w = spoken("A kokoro, a KOKORO!", &dict);
        assert_eq!(w[0].original, "A");
        assert_ne!(w[0].spoken, "Koh-KOR-oh");
        assert_eq!(w[1].spoken, "Koh-KOR-oh");
        assert_eq!(w[1].punct, Some(','));
        assert_eq!(w[3].spoken, "Koh-KOR-oh");

        let mut strict = entry("Polish", "POH-lish");
        strict.case_sensitive = true;
        let dict = Dictionary::new(&[strict]);
        let w = spoken("polish Polish, POLISH", &dict);
        assert_eq!(w[0].spoken, "polish");
        assert_eq!(w[1].spoken, "POH-lish");
        assert_eq!(w[2].spoken, "POLISH");
    }

    #[test]
    fn matches_whole_words_and_quotes() {
        let dict = Dictionary::new(&[entry("read", "red")]);
        let w = spoken("\"Read\" the reader's already-read book.", &dict);
        assert_eq!(w[0].spoken, "red");
        assert_eq!(w[1].spoken, "the");
        assert_eq!(w[2].spoken, "reader's");
        assert_eq!(w[3].spoken, "already-read");
        assert_eq!(w[4].spoken, "book");
        assert_eq!(w[0].original, "\"Read\"");
    }

    #[test]
    fn phrases_become_one_spoken_word() {
        let dict = Dictionary::new(&[entry("New York", "Noo Yawk"), entry("York", "Yark")]);
        let w = spoken("Visit New York and York.", &dict);
        assert_eq!(w[1].original, "New York");
        assert_eq!(w[1].spoken, "Noo Yawk");
        assert_eq!(w[3].spoken, "Yark");
    }

    #[test]
    fn project_entries_override_global_ones() {
        let global = Dictionary::new(&[entry("Kokoro", "Koh-KOR-oh"), entry("Gif", "jif")]);
        let over = global.overlay(&[entry("Kokoro", "Ko-KO-ro")]);
        let w = spoken("Kokoro gif", &over);
        assert_eq!(w[0].spoken, "Ko-KO-ro");
        assert_eq!(w[1].spoken, "jif");
    }

    #[test]
    fn parses_the_file_and_skips_bad_entries() {
        let (dict, warnings) = Dictionary::parse(
            "Kokoro = \"nope\"\n\n[Nyarlathotep]\nsay = \"Ny-AR-luh-thoh-tep\"\n\n[GB]\nipa = \"dʒiː biː\"\ncase_sensitive = true\n\n[Both]\nsay = \"x\"\nipa = \"y\"\n\n[Empty]\n",
        );
        assert_eq!(dict.len(), 2);
        assert_eq!(warnings.len(), 3, "{warnings:?}");
        assert_eq!(
            dict.get("nyarlathotep").unwrap().say.as_deref(),
            Some("Ny-AR-luh-thoh-tep")
        );
        let strict = dict.get("GB").unwrap();
        assert!(strict.case_sensitive);
        assert_eq!(strict.ipa.as_deref(), Some("dʒiː biː"));
    }

    #[test]
    fn phonemes_come_from_ipa_entries() {
        let mut e = entry("Kokoro", "x");
        e.say = None;
        e.ipa = Some("kɒkəɹoʊ".into());
        let dict = Dictionary::new(&[e]);
        assert_eq!(dict.phonemes("Kokoro,"), Some("kɒkəɹoʊ"));
        assert_eq!(dict.phonemes("kokoro"), Some("kɒkəɹoʊ"));
        assert_eq!(dict.phonemes("Kokoros"), None);
        // A respelling entry has no phonemes.
        assert_eq!(
            Dictionary::new(&[entry("Gif", "jif")]).phonemes("gif"),
            None
        );
    }

    #[test]
    fn a_missing_file_is_an_empty_dictionary() {
        let (dict, warnings) = Dictionary::load(Path::new("/nonexistent/clipcut-home"));
        assert!(dict.is_empty());
        assert!(warnings.is_empty());
    }
}
