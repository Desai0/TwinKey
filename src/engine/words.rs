use super::{
    Engine, Rules,
    layout::{self, cyr},
    rules::title,
};
use crate::{
    config::Settings,
    platform::{Change, Layout},
};
use fst::{IntoStreamer, Map, Streamer};
use std::sync::LazyLock;

static EN: LazyLock<Map<&[u8]>> =
    LazyLock::new(|| Map::new(&include_bytes!(concat!(env!("OUT_DIR"), "/en.fst"))[..]).unwrap());
static RU: LazyLock<Map<&[u8]>> =
    LazyLock::new(|| Map::new(&include_bytes!(concat!(env!("OUT_DIR"), "/ru.fst"))[..]).unwrap());

pub(super) fn total(ascii: bool) -> u64 {
    (if ascii { &EN } else { &RU }).get("").unwrap()
}
pub(super) fn freq(word: &str) -> u64 {
    if word.is_empty() {
        return 0;
    }
    static TERMS: LazyLock<std::collections::HashSet<&'static str>> = LazyLock::new(|| {
        include_str!("../../data/terms.txt")
            .split_whitespace()
            .collect()
    });
    let n = if word.is_ascii() {
        EN.get(word)
    } else {
        RU.get(word.replace('ё', "е"))
    }
    .unwrap_or(0);
    if n < 1200 && TERMS.contains(word) {
        1200
    } else {
        n
    }
}

pub(super) fn starts_word(prefix: &str) -> bool {
    let lexicon = if prefix.is_ascii() { &EN } else { &RU };
    let mut stream = lexicon.range().ge(prefix).into_stream();
    stream
        .next()
        .is_some_and(|(key, _)| key.starts_with(prefix.as_bytes()))
}

pub(super) fn personal_case(source: &str, to: &str, ru: Layout) -> String {
    // When the rule is a direct layout conversion, replay the physical keys.
    // Uppercase, mixed case and punctuation keys then match double Shift.
    let converted = layout::manual(source, ru, layout::direction(source, ru));
    if converted.to_lowercase() == to {
        converted
    } else {
        match_case(source, to)
    }
}

fn match_case(source: &str, to: &str) -> String {
    if source.chars().any(char::is_uppercase) && !source.chars().any(char::is_lowercase) {
        to.to_uppercase()
    } else if source.starts_with(char::is_uppercase) {
        title(to)
    } else {
        to.to_owned()
    }
}

pub(super) fn normal_case(word: &str) -> bool {
    let mut chars = word.chars();
    chars.next();
    chars.all(|c| !c.is_uppercase()) || word.chars().all(|c| !c.is_lowercase())
}

pub(super) fn capitals(word: &str) -> String {
    let chars: Vec<_> = word.chars().collect();
    if chars.len() >= 3
        && chars[0].is_uppercase()
        && chars[1].is_uppercase()
        && chars[2..].iter().all(|c| c.is_lowercase())
    {
        return title(&word.to_lowercase());
    }
    if chars.len() >= 3 && chars[0].is_lowercase() && chars[1..].iter().all(|c| c.is_uppercase()) {
        return title(&word.to_lowercase());
    }
    word.to_owned()
}

// Only fix unknown words, preferring isolated adjacent transpositions and key
// repeats. Unrelated or nearly equally likely candidates cancel the edit.
fn near_miss(word: &str) -> Option<String> {
    let mut chars: Vec<char> = word.chars().collect();
    let n = chars.len();
    if !(4..=18).contains(&n) || chars.windows(3).any(|s| s[0] == s[1] && s[1] == s[2]) {
        return None;
    }
    let mut best = String::new();
    let (mut top, mut runner) = (0, 0);
    let mut offer = |candidate: String, weight: u64| {
        let score = freq(&candidate) * weight;
        if score <= 600 || candidate == best {
            return;
        }
        if score > top {
            runner = top;
            top = score;
            best = candidate;
        } else {
            runner = runner.max(score);
        }
    };
    for i in 1..n {
        if chars[i - 1] != chars[i] {
            chars.swap(i - 1, i);
            let candidate: String = chars.iter().collect();
            if n > 4 || freq(&candidate) > 2500 {
                offer(candidate, 5);
            }
            chars.swap(i - 1, i);
        } else if i > 1 && i + 1 < n {
            offer(
                chars
                    .iter()
                    .enumerate()
                    .filter(|(j, _)| *j != i)
                    .map(|(_, c)| *c)
                    .collect(),
                3,
            );
        }
    }
    // A missed key can be any letter. Limit this less certain rule to longer words.
    if n >= 6 || (n == 4 && word.is_ascii()) {
        let alphabet = if word.is_ascii() {
            "abcdefghijklmnopqrstuvwxyz"
        } else {
            "абвгдежзийклмнопрстуфхцчшщъыьэюя"
        };
        for i in 1..n {
            for c in alphabet.chars() {
                chars.insert(i, c);
                let candidate: String = chars.iter().collect();
                if n > 4 || freq(&candidate) > 100_000 {
                    offer(candidate, 1);
                }
                chars.remove(i);
            }
        }
    }
    (top > 600 && top >= runner * 4).then_some(best)
}

impl Rules {
    pub(super) fn spelling(&self, word: &str, cfg: &Settings) -> String {
        let key = word.to_lowercase();
        let popular = freq(&key);
        let protected = self.slang.contains(key.as_str());
        if matches!(
            key.as_str(),
            "спб"
                | "мгу"
                | "сша"
                | "вуз"
                | "сми"
                | "мск"
                | "гугл"
                | "ios"
                | "ccleaner"
                | "iphone"
                | "ipad"
                | "macos"
                | "github"
                | "youtube"
                | "linkedin"
                | "openai"
                | "api"
                | "sql"
                | "xml"
                | "css"
                | "html"
                | "json"
        ) {
            return word.to_owned();
        }
        let mut chars = word.chars();
        let first = chars.next();
        let shorter = chars.as_str();
        // A held first key should not cost a genuine doubled consonant (ссора, book).
        if cfg.capitals
            && !protected
            && popular == 0
            && word.chars().count() >= 4
            && first.is_some_and(char::is_uppercase)
            && chars
                .next()
                .is_some_and(|second| second.to_lowercase().eq(first.unwrap().to_lowercase()))
            && shorter.chars().skip(1).all(char::is_lowercase)
            && freq(&shorter.to_lowercase()) >= 250
        {
            let fixed = title(&shorter.to_lowercase());
            return if cfg.yo {
                self.restore_yo(&fixed)
            } else {
                fixed
            };
        }
        let mut out = if cfg.capitals
            && (popular > 0 || self.typos.contains_key(&key))
            && (!protected || popular > 1000)
        {
            capitals(word)
        } else {
            word.to_owned()
        };
        if !normal_case(&out) {
            return out;
        }
        if cfg.typos && !protected && !word.chars().all(char::is_uppercase) {
            if let Some(better) = self.typos.get(&key)
                && (popular < 200 || freq(better) > popular * 50)
            {
                out = match_case(&out, better);
            } else if popular == 0
                && let Some(better) = near_miss(&key)
            {
                out = match_case(&out, &better);
            }
        }
        if cfg.yo {
            out = self.restore_yo(&out);
        }
        out
    }
}

pub(super) fn trim(token: &str) -> (&str, &str, &str) {
    let rest = token.trim_start_matches(['«', '“', '(', '”', '"', '—', '‘']);
    let core = rest.trim_end_matches(['.', ',', '!', '?', ':', ';', '…', '»', '”', ')', '"', '’']);
    (
        &token[..token.len() - rest.len()],
        core,
        &rest[core.len()..],
    )
}

impl Engine {
    pub(super) fn correct(
        &self,
        token: &str,
        boundary: bool,
        cfg: &Settings,
        ru: Layout,
    ) -> (String, Change) {
        let skip = || (token.to_owned(), Change::None);
        if token.is_empty()
            || token.chars().count() > 48
            || token.contains(|c: char| c.is_numeric() || "@_#=+%$~|".contains(c))
            || token.contains("://")
            || token.contains("..")
            || token.contains(['—', '-']) && token != "--"
        {
            return skip();
        }
        if cfg.typography && token == "--" {
            return ("—".to_owned(), Change::Typo);
        }
        let (pre, word, post) = trim(token);
        let key = word.to_lowercase();
        if cfg.words.contains(&key) || cfg.words.contains(&token.to_lowercase()) {
            return skip();
        }
        if boundary && let Some(better) = cfg.replacements.get(&key) {
            let fixed = personal_case(word, better, ru);
            let switch = layout::direction(word, ru) != layout::direction(&fixed, ru);
            return (
                format!("{pre}{fixed}{post}"),
                if switch { Change::Auto } else { Change::Typo },
            );
        }
        if word.is_empty()
            || (word.chars().any(cyr) && word.chars().any(|c| c.is_ascii_alphabetic()))
        {
            return skip();
        }
        if boundary
            && cfg.typos
            && word.ends_with(['б', 'ю'])
            && freq(&key) == 0
            && word.chars().count() >= 5
        {
            let base = &word[..word.len() - 2];
            if freq(&base.to_lowercase()) > 250 {
                let punct = if word.ends_with('б') { ',' } else { '.' };
                return (format!("{pre}{base}{punct}{post}"), Change::Typo);
            }
        }
        if boundary
            && cfg.typography
            && word.starts_with('Э')
            && word.ends_with('Э')
            && word.len() > 6
        {
            let base = &word[2..word.len() - 2];
            if freq(&base.to_lowercase()) > 0 {
                return (format!("«{base}»{post}"), Change::Typo);
            }
        }
        if !boundary
            || !word.chars().all(|c| cyr(c) || c.is_ascii_alphabetic())
            || (cfg.learning && self.vocabulary.familiar(&key))
        {
            return skip();
        }
        let out = self.rules.spelling(word, cfg);
        if out == word {
            skip()
        } else {
            (format!("{pre}{out}{post}"), Change::Typo)
        }
    }
}
