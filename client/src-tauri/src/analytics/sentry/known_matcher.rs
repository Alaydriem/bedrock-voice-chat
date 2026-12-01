use std::collections::HashMap;

use aho_corasick::{AhoCorasick, MatchKind};
use common::structs::telemetry::KnownIdentifier;

/// Finds known server addresses or player names in free text: literal, case-insensitive
/// (Unicode lowercase, not only ASCII) and whole-word.
pub struct KnownMatcher {
    automaton: Option<AhoCorasick>,
    references: Vec<Option<String>>,
    has_colon: Vec<bool>,
    host_like: bool,
}

impl KnownMatcher {
    /// `host_like` treats `.` and `-` as part of the word, so `example.com` is not matched
    /// inside `play.example.com` and `203.0.113.7` not inside `203.0.113.70`.
    pub fn new(entries: &[KnownIdentifier], min_chars: usize, host_like: bool) -> Self {
        // One pattern per lowercase name. A name known both with and without a game keeps the
        // entry that has a reference, whichever was registered first.
        let mut kept: Vec<&KnownIdentifier> = Vec::new();
        let mut patterns: Vec<String> = Vec::new();
        let mut index_of: HashMap<String, usize> = HashMap::new();
        for entry in entries.iter().filter(|entry| entry.raw.chars().count() >= min_chars) {
            let pattern = entry.raw.to_lowercase();
            match index_of.get(&pattern) {
                Some(&index) if kept[index].reference.is_none() => kept[index] = entry,
                Some(_) => {}
                None => {
                    index_of.insert(pattern.clone(), kept.len());
                    kept.push(entry);
                    patterns.push(pattern);
                }
            }
        }
        let automaton = if patterns.is_empty() {
            None
        } else {
            // Standard semantics, so every overlapping occurrence is reported; `replace` picks
            // among them after the whole-word check.
            AhoCorasick::builder()
                .match_kind(MatchKind::Standard)
                .build(&patterns)
                .ok()
        };

        Self {
            automaton,
            references: kept.iter().map(|entry| entry.reference.clone()).collect(),
            has_colon: patterns.iter().map(|pattern| pattern.contains(':')).collect(),
            host_like,
        }
    }

    /// Calls `found(reference)` for each match and replaces it with `<label:reference>`, or with
    /// a bare `<label>` when the entry has no reference.
    pub fn replace(&self, text: &str, label: &str, mut found: impl FnMut(&str)) -> String {
        let Some(automaton) = self.automaton.as_ref() else {
            return text.to_string();
        };

        let (lower, origin) = Self::fold(text);

        // Every occurrence, then leftmost first and longest first among equals. A longer name
        // that fails the whole-word check must not hide a shorter one inside it ("Big Al" in
        // "Big Alex" leaves "Alex" to match).
        let mut candidates: Vec<(usize, usize, usize)> = automaton
            .find_overlapping_iter(&lower)
            .map(|m| (origin[m.start()].0, origin[m.end() - 1].1, m.pattern().as_usize()))
            .collect();
        candidates.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));

        let mut out = String::with_capacity(text.len());
        let mut cursor = 0;

        for (start, end, pattern) in candidates {
            if start < cursor || !self.bounded(text, start, end, self.has_colon[pattern]) {
                continue;
            }
            out.push_str(&text[cursor..start]);
            out.push('<');
            out.push_str(label);
            if let Some(reference) = self.references[pattern].as_deref() {
                out.push(':');
                out.push_str(reference);
                found(reference);
            }
            out.push('>');
            cursor = end;
        }

        out.push_str(&text[cursor..]);
        out
    }

    // The lowercase text, and for each of its bytes the byte span of the source character it
    // came from. Lowercasing can change a character's length (`İ` becomes two characters), so
    // match offsets in the lowercase text are mapped back through this table.
    fn fold(text: &str) -> (String, Vec<(usize, usize)>) {
        let mut lower = String::with_capacity(text.len());
        let mut origin = Vec::with_capacity(text.len());
        for (start, c) in text.char_indices() {
            let end = start + c.len_utf8();
            for folded in c.to_lowercase() {
                lower.push(folded);
                origin.extend(std::iter::repeat_n((start, end), folded.len_utf8()));
            }
        }
        (lower, origin)
    }

    fn bounded(&self, text: &str, start: usize, end: usize, has_colon: bool) -> bool {
        let before = text[..start].chars().next_back();
        let mut after_chars = text[end..].chars();
        let after = after_chars.next();

        let joins = |c: char| {
            c.is_alphanumeric()
                || c == '_'
                || (self.host_like && c == '-')
                || (has_colon && c == ':')
        };

        if before.is_some_and(|c| joins(c) || (self.host_like && c == '.')) {
            return false;
        }
        match after {
            Some(c) if joins(c) => false,
            // A trailing dot ends a sentence; a dot followed by more of a name continues it.
            Some('.') if self.host_like => !after_chars.next().is_some_and(|c| c.is_alphanumeric()),
            _ => true,
        }
    }
}
