#[cfg(test)]
mod context_tests;
mod layout;
mod letters;
mod model;
mod rules;
mod words;
use crate::config::Settings;
use crate::platform::{Action, Change, Layout, Snapshot, Trigger};
pub use layout::manual;
pub use rules::Rules;
use std::collections::{HashMap, hash_map::RandomState};
use std::hash::BuildHasher;
use std::sync::Arc;
use std::time::{Duration, Instant};

struct LastEdit {
    focus: u64,
    original: String,
    corrected: String,
    source: Layout,
    time: Instant,
    erased: bool,
    anchor: Option<u64>,
    suppressed: bool,
}

#[derive(Default)]
struct Vocabulary {
    salt: RandomState,
    scores: HashMap<u64, u8>,
}
impl Vocabulary {
    fn observe(&mut self, word: &str) {
        if learnable(word) {
            if self.scores.len() >= 4096 {
                self.scores.retain(|_, v| *v >= 3);
            }
            if self.scores.len() >= 4096 {
                self.scores.clear();
            }
            let n = self.scores.entry(self.salt.hash_one(word)).or_default();
            *n = n.saturating_add(1);
        }
    }
    fn familiar(&self, word: &str) -> bool {
        self.scores
            .get(&self.salt.hash_one(word))
            .copied()
            .unwrap_or(0)
            >= 3
    }
}
// A bounded fingerprint keeps retry detection local without retaining the
// text preceding a correction.
fn anchor(head: &str) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hash = DefaultHasher::new();
    for c in head.chars().rev().take(12) {
        c.hash(&mut hash);
    }
    hash.finish()
}

fn matches_suffix(text: &str, suffix: &str) -> bool {
    text.strip_suffix(suffix)
        .is_some_and(|head| head.is_empty() || head.ends_with(char::is_whitespace))
}

fn learnable(word: &str) -> bool {
    (3..=24).contains(&word.chars().count())
        && (word.chars().all(layout::cyr) || word.chars().all(|c| c.is_ascii_alphabetic()))
}

pub struct Engine {
    rules: Arc<Rules>,
    last: Option<LastEdit>,
    vocabulary: Vocabulary,
}

impl Engine {
    pub fn new(rules: Arc<Rules>) -> Self {
        Self {
            rules,
            last: None,
            vocabulary: Vocabulary::default(),
        }
    }
    pub fn reset(&mut self) {
        self.last = None;
    }
    pub fn forget(&mut self) {
        self.reset();
        self.vocabulary = Vocabulary::default();
    }
    pub fn applied(&mut self, action: &Action) {
        if action.change == Change::Switch {
            return;
        }
        self.last = None;
        if matches!(
            action.change,
            Change::Auto | Change::Typo | Change::Undo | Change::Reject
        ) {
            self.last = Some(LastEdit {
                focus: action.focus,
                original: action.original.trim_end().to_owned(),
                corrected: action.insert.trim_end().to_owned(),
                source: action.previous,
                time: Instant::now(),
                erased: false,
                anchor: action.anchor,
                suppressed: matches!(action.change, Change::Undo | Change::Reject),
            });
        }
    }

    pub(crate) fn can_reject(&self, s: Snapshot<'_>) -> bool {
        self.last.as_ref().is_some_and(|edit| {
            !edit.suppressed
                && !edit.erased
                && edit.focus == s.focus
                && edit.time.elapsed() < Duration::from_secs(30)
                && s.selection.is_empty()
                && s.before
                    .trim_end_matches([' ', '\t', '\u{a0}'])
                    .strip_suffix(&edit.corrected)
                    .is_some_and(|head| {
                        (head.is_empty() || head.ends_with(char::is_whitespace))
                            && edit.anchor == Some(anchor(head))
                    })
        })
    }

    pub fn plan(
        &mut self,
        s: Snapshot<'_>,
        cfg: &Settings,
        russian: Layout,
    ) -> (Action, Option<String>) {
        let mut learned = None;
        let action = self.decide(s, cfg, russian, &mut learned);
        (action, learned)
    }

    fn decide(
        &mut self,
        s: Snapshot<'_>,
        cfg: &Settings,
        russian: Layout,
        learned: &mut Option<String>,
    ) -> Action {
        let skip = Action::default();
        if s.layout == Layout::Other || (s.trigger == Trigger::Reject && !self.can_reject(s)) {
            return skip;
        }
        let ru = if matches!(s.layout, Layout::Ru | Layout::RuMac) {
            s.layout
        } else {
            russian
        };
        if s.trigger == Trigger::Switch {
            return Action {
                layout: Some(layout::opposite(s.layout, ru)),
                change: Change::Switch,
                ..skip
            };
        }
        if !s.selection.is_empty() {
            if s.trigger != Trigger::Convert {
                return skip;
            }
            let out = manual(s.selection, ru, s.layout);
            return manual_edit(s.selection, out, ru);
        }
        let text = s.before.trim_end_matches([' ', '\t', '\u{a0}']);
        let tail = &s.before[text.len()..];
        let word = text.rsplit(char::is_whitespace).next().unwrap_or("");
        if let Some(edit) = &self.last
            && (edit.focus != s.focus || edit.time.elapsed() > Duration::from_secs(30))
        {
            self.reset();
        }
        if let Some(edit) = &mut self.last {
            if s.trigger == Trigger::Erase && cfg.learning && !edit.suppressed {
                // Deleting just a trailing separator preserves undo. A partial
                // deletion also starts a retry, even for multi-word output.
                edit.erased |= !matches_suffix(text, &edit.corrected);
                return skip;
            }
            // A correction may cover several words. Only undo the exact
            // suffix on a token boundary, never just its final word.
            if !edit.erased
                && text
                    .strip_suffix(&edit.corrected)
                    .is_some_and(|head| head.is_empty() || head.ends_with(char::is_whitespace))
            {
                if matches!(s.trigger, Trigger::Convert | Trigger::Reject) && !edit.suppressed {
                    let original = edit.original.clone();
                    return Action {
                        change: if s.trigger == Trigger::Reject {
                            Change::Reject
                        } else {
                            Change::Undo
                        },
                        previous: s.layout,
                        focus: s.focus,
                        delete: edit.corrected.chars().count() + tail.chars().count(),
                        insert: original + tail,
                        layout: Some(edit.source),
                        original: edit.corrected.clone(),
                        anchor: edit.anchor,
                    };
                }
                if s.trigger != Trigger::Convert {
                    return skip;
                }
            }
            if edit.erased && cfg.learning && s.trigger != Trigger::Convert {
                let from = edit.original.to_lowercase();
                // Match the position before the original edit, not an
                // unrelated later word that happens to share its prefix.
                let retry = std::iter::once(0)
                    .chain(
                        text.match_indices(char::is_whitespace)
                            .map(|(i, c)| i + c.len()),
                    )
                    .find(|&i| edit.anchor == Some(anchor(&text[..i])))
                    .map(|i| text[i..].to_lowercase());
                if let Some(typed) = retry
                    && from.starts_with(&typed)
                {
                    if from == typed && from.split_whitespace().all(learnable) {
                        *learned = Some(from);
                        self.reset();
                    }
                    return skip;
                }
                self.reset();
            }
        }
        if word.is_empty() || matches!(s.trigger, Trigger::Erase | Trigger::Toggle) {
            return skip;
        }
        if s.trigger == Trigger::Convert {
            return manual_edit(
                &format!("{word}{tail}"),
                manual(word, ru, s.layout) + tail,
                ru,
            );
        }
        if !cfg.automatic || word.chars().count() > 48 || tail.chars().count() > 1 {
            return skip;
        }
        let boundary = s.trigger == Trigger::Boundary;
        if !boundary && !cfg.instant && !cfg.typography {
            return skip;
        }
        // Comma, semicolon and period are also Cyrillic letter keys.
        // Delay an ambiguous prefix only until the next character or space.
        if boundary
            && tail.is_empty()
            && word.ends_with([',', ';', '.', ':'])
            && layout::direction(word, ru) == Layout::En
        {
            let mapped = layout::flip(word, Layout::En, ru).to_lowercase();
            if words::starts_word(&mapped.replace('ё', "е")) {
                return skip;
            }
        }
        // A manual undo is a boundary. Later words may still be corrected,
        // but the decoder must not silently include the rejected edit again.
        let context = if let Some(edit) = self.last.as_ref().filter(|e| e.suppressed)
            && let Some((head, rest)) = text.rsplit_once(&edit.corrected)
            && (head.is_empty() || head.ends_with(char::is_whitespace))
            && rest.starts_with(char::is_whitespace)
        {
            rest.trim_start()
        } else {
            text
        };
        let (original, replacement, kind) = self.correct_suffix(context, boundary, cfg, ru);
        if replacement == original {
            if boundary && cfg.learning && tail == " " {
                self.vocabulary.observe(&word.to_lowercase());
            }
            return skip;
        }
        let new_layout = layout::direction(&replacement, ru);
        Action {
            delete: original.chars().count() + tail.chars().count(),
            insert: replacement + tail,
            layout: (kind == Change::Auto && new_layout != Layout::Other).then_some(new_layout),
            original: original.to_owned(),
            anchor: text.strip_suffix(original).map(anchor),
            previous: s.layout,
            change: kind,
            focus: s.focus,
        }
    }

    /// Demonstrate the same end-of-word policy without observing or learning input.
    pub fn preview(&self, text: &str, cfg: &Settings) -> String {
        let ru = if cfg.mac_keys {
            Layout::RuMac
        } else {
            Layout::Ru
        };
        let mut result = String::new();
        for token in text.split_inclusive(char::is_whitespace) {
            let word = token.trim_end();
            result.push_str(word);
            if !word.is_empty() {
                let (original, corrected, _) = self.correct_suffix(&result, true, cfg, ru);
                result.truncate(result.len() - original.len());
                result.push_str(&corrected);
            }
            result.push_str(&token[word.len()..]);
        }
        result
    }
}

fn manual_edit(word: &str, out: String, ru: Layout) -> Action {
    if word == out {
        return Action::default();
    }
    let layout = layout::direction(&out, ru);
    Action {
        insert: out,
        delete: word.chars().count(),
        layout: (layout != Layout::Other).then_some(layout),
        change: Change::Manual,
        ..Default::default()
    }
}
