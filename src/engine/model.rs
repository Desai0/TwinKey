//! Local two-layout decoder. Compare the likelihood of keeping the caret
//! suffix with that of reinterpreting a contiguous run of physical keys.
//! Previous words are evidence, not a reason to translate the whole line.
use super::{
    Engine, layout,
    words::{capitals, freq, normal_case, starts_word, total, trim},
};
use crate::{
    config::Settings,
    platform::{Change, Layout},
};
use fst::Map;
use std::sync::LazyLock;

type Counts = Map<&'static [u8]>;
static EN: LazyLock<Counts> =
    LazyLock::new(|| Map::new(&include_bytes!(concat!(env!("OUT_DIR"), "/eng.fst"))[..]).unwrap());
static RU: LazyLock<Counts> =
    LazyLock::new(|| Map::new(&include_bytes!(concat!(env!("OUT_DIR"), "/rus.fst"))[..]).unwrap());
const WINDOW: usize = 4;

fn canonical(s: &str) -> String {
    s.to_lowercase().replace('ё', "е")
}
fn corpus(key: &str) -> &'static Counts {
    if key.is_ascii() { &EN } else { &RU }
}
fn count(key: &str) -> u64 {
    corpus(key).get(key).unwrap_or_default()
}
fn vocabulary_word(s: &str) -> bool {
    !s.is_empty() && (s.chars().all(layout::cyr) || s.bytes().all(|c| c.is_ascii_alphabetic()))
}

struct Word {
    key: String,
    // Interpolate the conversational unigram lexicon with sentence data.
    log_p: f64,
    seen: u64,
    common: u64,
    slang: bool,
    len: usize,
}
impl Word {
    fn new(raw: &str, e: &Engine) -> Self {
        let key = canonical(raw);
        let len = key.chars().count();
        let seen = count(&key);
        let common = freq(&key);
        let slang = e.rules.slang.contains(key.as_str());
        let total = total(key.is_ascii()) as f64;
        let p = 0.55 * (seen as f64 / corpus(&key).get("").unwrap() as f64)
            + 0.45 * (common as f64 / total);
        let log_p = p.max(if slang { 0.00005 } else { 0.00000002 }).log2();
        Self {
            key,
            log_p,
            seen,
            common,
            slang,
            len,
        }
    }
    fn plausible(&self) -> bool {
        match self.len {
            0 => false,
            1 => self.seen >= 5000,
            2 => self.seen >= 15 || self.common >= 1000 || self.slang,
            3 => self.seen >= 8 || self.common >= 200 || self.slang,
            _ => self.seen >= 3 || self.common >= 10 || self.slang,
        }
    }

    // Log likelihood relative to the unigram. Unseen contexts back off
    // instead of vetoing a phrase. Rare histories get more smoothing.
    fn context(&self, older: &str, prev: &str) -> f64 {
        if prev.is_empty() {
            return 0.;
        }
        if prev != "^" && prev.is_ascii() != self.key.is_ascii() {
            return -1.;
        }
        let map = corpus(&self.key);
        let get = |key: &str| map.get(key).unwrap_or_default() as f64;
        let base = self.log_p.exp2();
        let pair = get(&format!("{prev} {}", self.key));
        let p2 = if pair > 0. {
            0.4 * base + 0.6 * pair / (get(prev) + 50.)
        } else {
            base
        };
        let mut p = p2;
        if !older.is_empty() {
            let history = format!("{older} {prev}");
            let triple = get(&format!("{history} {}", self.key));
            if triple > 0. {
                p = 0.35 * p2 + 0.65 * triple / (get(&history) + 25.);
            }
        }
        (p / base).log2().clamp(-1., 6.)
    }
}

fn char_cost(word: &str) -> f64 {
    use super::letters::{HISTORY, STRIDE, letter};
    let costs = if word.is_ascii() {
        include_bytes!(concat!(env!("OUT_DIR"), "/en.costs"))
    } else {
        include_bytes!(concat!(env!("OUT_DIR"), "/ru.costs"))
    };
    let mut state = 0;
    let mut bits = 0.;
    for symbol in word.chars().map(letter).chain([Some(0)]) {
        if let Some(c) = symbol {
            bits += costs[state * STRIDE + c] as f64 / 8.;
            state = (state * STRIDE + c) % HISTORY;
        } else {
            // A punctuation key is evidence for the other layout, but not
            // enough to authorize a replacement on its own.
            bits += 7.;
            state = 0;
        }
    }
    bits
}

// Use character evidence only at a completed word, when both dictionaries
// are silent. Require an ordinary-looking target and a wide margin.
fn unseen_candidate(
    token: &str,
    source: Layout,
    ru: Layout,
    e: &Engine,
    src: &Word,
) -> Option<Candidate> {
    if src.common != 0
        || src.seen != 0
        || src.slang
        || !(6..=28).contains(&src.len)
        || token.contains(['/', ':', '\\', '@', '<', '>'])
        || token.chars().all(char::is_uppercase)
        || e.rules.typos.contains_key(&src.key)
    {
        return None;
    }
    let rendered = layout::flip(token, source, ru);
    let (pre, body, post) = trim(&rendered);
    if !pre.is_empty() || !post.is_empty() || !vocabulary_word(body) || !normal_case(body) {
        return None;
    }
    let mut alt = Word::new(body, e);
    let cost = char_cost(&alt.key);
    let margin = char_cost(&canonical(token)) - cost;
    if cost > 4.5 * (alt.len + 1) as f64 || margin < 16. || margin < 1.6 * alt.len as f64 {
        return None;
    }
    // Discount evidence from correlated character windows.
    alt.log_p = src.log_p + (0.5 * margin).min(11.);
    Some(Candidate { alt, rendered })
}

struct Candidate {
    alt: Word,
    rendered: String,
}

struct Entry<'a> {
    offset: usize,
    token: &'a str,
    original: Word,
    candidate: Option<Candidate>,
}

// Leading quotes and final comma/period can be real letters in ЙЦУКЕН.
// Try both interpretations without treating quotes around a real word as keys.
fn alternative(token: &str, source: Layout, ru: Layout, e: &Engine) -> Option<Candidate> {
    let (left, core, right) = trim(token);
    let mut best = None;
    let mut score = f64::NEG_INFINITY;
    let variants = [("", token, ""), (left, core, right)];
    for (i, (prefix, word, suffix)) in variants.into_iter().enumerate() {
        if i == 0 && !core.is_empty() && right.ends_with(['?', '!']) {
            continue;
        }
        if i == 1 && word == token {
            break;
        }
        let flip = layout::flip(word, source, ru);
        let (pre, body, post) = trim(&flip);
        if !vocabulary_word(body) || (!normal_case(body) && capitals(body) == body) {
            continue;
        }
        let alt = Word::new(body, e);
        if !alt.plausible() {
            continue;
        }
        // A genuine dictionary word using all the letter keys outranks
        // a clipped prefix that happens to be more common.
        let rank = alt.log_p
            + alt.len.min(8) as f64 * 2.
            + if i == 0 && word != core && pre.is_empty() && post.is_empty() {
                10.
            } else {
                0.
            };
        if rank > score {
            best = Some(Candidate {
                alt,
                rendered: format!("{prefix}{pre}{body}{post}{suffix}"),
            });
            score = rank;
        }
    }
    best
}

impl Engine {
    fn entry<'a>(
        &self,
        token: &'a str,
        offset: usize,
        completed: bool,
        cfg: &Settings,
        ru: Layout,
    ) -> Option<Entry<'a>> {
        let (_, body, _) = trim(token);
        if body.is_empty()
            || token.chars().count() > 48
            || !token.chars().all(|c| {
                layout::cyr(c)
                    || c.is_ascii_alphabetic()
                    || "[]{};:'\",./?!<>«»“”‘’()…".contains(c)
                    || c == '\u{60}'
                    || c == '\\'
            })
            || token.contains("..")
            || (token.chars().any(layout::cyr) && token.bytes().any(|c| c.is_ascii_alphabetic()))
        {
            return None;
        }
        let key = body.to_lowercase();
        if cfg.replacements.contains_key(&key)
            || cfg.words.contains(&key)
            || cfg.words.contains(&token.to_lowercase())
            || (cfg.learning && self.vocabulary.familiar(&key))
        {
            return None;
        }
        let source = layout::direction(body, ru);
        if source == Layout::Other {
            return None;
        }
        let original = Word::new(body, self);
        let uppercase = body.chars().all(char::is_uppercase);
        let candidate = if (uppercase && (2..=4).contains(&original.len))
            || !normal_case(body) && capitals(body) == body
        {
            None
        } else {
            alternative(token, source, ru, self)
                .or_else(|| {
                    if completed {
                        unseen_candidate(token, source, ru, self, &original)
                    } else {
                        None
                    }
                })
                .filter(|c| {
                    // No high-confidence sentence should turn an existing
                    // common word or a product name into an unrelated one.
                    let advantage = c.alt.log_p - original.log_p;
                    let loses_letters = original.seen > 0
                        && original.common >= 250
                        && c.alt.len < original.len
                        && vocabulary_word(body);
                    !loses_letters
                        && (advantage > 1.
                            || original.len == 1 && advantage > 0.
                            || original.slang && advantage > -3. && c.alt.seen >= 50)
                })
        };
        Some(Entry {
            offset,
            token,
            original,
            candidate,
        })
    }

    fn decode<'a>(
        &self,
        text: &'a str,
        boundary: bool,
        cfg: &Settings,
        ru: Layout,
    ) -> Option<(&'a str, String)> {
        let mut head = text;
        let mut entries: Vec<Entry<'_>> = Vec::with_capacity(WINDOW);
        for index in 0..WINDOW {
            let token = head.rsplit(char::is_whitespace).next()?;
            let offset = head.len() - token.len();
            if token.is_empty() {
                break;
            }
            let Some(entry) = self.entry(token, offset, boundary || index > 0, cfg, ru) else {
                break;
            };
            if index > 0
                && !trim(token).2.is_empty()
                && entry
                    .candidate
                    .as_ref()
                    .is_none_or(|c| !trim(&c.rendered).2.is_empty())
            {
                break;
            }
            if index == 0 {
                if !boundary {
                    let mapped = &entry.candidate.as_ref()?.alt;
                    if !cfg.instant
                        || mapped.len < 3
                        || entry.original.common >= 500
                        || mapped.common < 800 && mapped.seen < 60
                        || (mapped.len >= 4 && starts_word(&entry.original.key))
                        || (mapped.len == 3 && (offset == 0 || mapped.common < 10_000))
                    {
                        return None;
                    }
                }
                if entry.candidate.is_none() && !entry.original.plausible() {
                    return None;
                }
            } else if entry.candidate.is_none() {
                break;
            }
            if let Some(first) = entries.first() {
                let output = first.candidate.as_ref().map_or(&first.original, |c| &c.alt);
                if entry.candidate.as_ref()?.alt.key.is_ascii() != output.key.is_ascii() {
                    break;
                }
            }
            entries.push(entry);
            let Some(remaining) = head[..offset].strip_suffix(' ') else {
                break;
            };
            head = remaining;
        }
        let anchor = entries.first()?.candidate.is_none();
        let best = (1 + usize::from(anchor)..=entries.len())
            .filter_map(|n| {
                self.log_odds(text, &entries[..n], boundary, anchor)
                    .map(|score| (n, score))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))?
            .0;
        let start = entries[best - 1].offset;
        let mut out = String::new();
        for entry in entries[..best].iter().rev() {
            if !out.is_empty() {
                out.push(' ');
            }
            if let Some(c) = &entry.candidate {
                let (pre, word, post) = trim(&c.rendered);
                if boundary {
                    out.push_str(pre);
                    out.push_str(&self.rules.spelling(word, cfg));
                    out.push_str(post);
                } else {
                    out.push_str(&c.rendered);
                }
            } else {
                out.push_str(entry.token);
            }
        }
        Some((&text[start..], out))
    }

    // Entries are ordered from the caret backwards. Compare joint
    // probabilities left-to-right, retaining the two preceding words for
    // each hypothesis. Thresholds are in bits (9 means odds of 512:1).
    fn log_odds(
        &self,
        text: &str,
        span: &[Entry<'_>],
        boundary: bool,
        anchor: bool,
    ) -> Option<f64> {
        let n = span.len();
        let first = span.last()?;
        if anchor && n == 2 && (first.original.slang || first.original.len < 2) {
            return None;
        }
        let prefix = &text[..first.offset];
        let mut context = prefix
            .rsplit(['\n', '\r', '\t'])
            .next()?
            .split_whitespace()
            .rev();
        let previous = context.next();
        let prior = previous
            .map(|s| canonical(trim(s).1))
            .unwrap_or_else(|| "^".into());
        let earlier = context
            .next()
            .map(|s| canonical(trim(s).1))
            .unwrap_or_else(|| {
                if previous.is_some() {
                    "^".into()
                } else {
                    String::new()
                }
            });
        let mut before = [earlier.as_str(), prior.as_str()];
        let mut after = before;
        let mut odds = 0.;
        let mut substantial = false;
        for (i, word) in span.iter().rev().enumerate() {
            let src = &word.original;
            let alt = word.candidate.as_ref().map_or(src, |c| &c.alt);
            let delta = alt.log_p - src.log_p + alt.context(after[0], after[1])
                - src.context(before[0], before[1]);
            if word.candidate.is_some() {
                if delta < 0. {
                    return None;
                }
                // Do not absorb the initial of a name or the last key of a shortcut.
                if i == 0
                    && src.len == 1
                    && prior != "^"
                    && prior.is_ascii() == src.key.is_ascii()
                    && (freq(&prior) > 100 || self.rules.slang.contains(prior.as_str()))
                {
                    return None;
                }
                let paired = after[1] != "^" && count(&format!("{} {}", after[1], alt.key)) >= 10;
                if n == 1 {
                    // Repeated-letter interjections and initials are ambiguous;
                    // contractions in English corpora also yield fragments like "ll".
                    let repeated =
                        src.len == 2 && src.key.chars().next() == src.key.chars().next_back();
                    if repeated || alt.len == 1 || (!boundary && alt.len < 4) {
                        return None;
                    }
                    if !paired
                        && (src.slang
                            || (src.len == 2 && src.seen > 0 && src.common > 0 && alt.seen < 1000))
                    {
                        return None;
                    }
                    if alt.len <= 3
                        && (src.seen > 1000 || alt.common < 1000 && alt.seen < 20 && !alt.slang)
                    {
                        return None;
                    }
                } else if src.slang && !paired {
                    // A slang collision needs corroboration from another
                    // mislaid word, not just a change in the language of prose.
                    let follows_error = i > 0 && !span[n - i].original.slang && src.len <= 3;
                    if !follows_error && (i != 0 || anchor && n == 2) {
                        return None;
                    }
                }
                substantial |= alt.len > 1;
            }
            odds += delta;
            before = [before[1], &src.key];
            after = [after[1], &alt.key];
        }
        if !substantial {
            if anchor || n != 2 {
                return None;
            }
            let key = format!(
                "^ {} {}",
                span[1].candidate.as_ref()?.alt.key,
                span[0].candidate.as_ref()?.alt.key
            );
            if count(&key) < 100 {
                return None;
            }
        }
        let threshold = if n > 1 {
            9.
        } else if !boundary {
            10.
        } else if first.original.len == 1 && first.candidate.as_ref()?.alt.len > 1 {
            4.
        } else if first.original.len <= 3 {
            7.5
        } else {
            6.
        };
        (odds >= threshold).then_some(odds)
    }

    pub(super) fn correct_suffix<'a>(
        &self,
        text: &'a str,
        boundary: bool,
        cfg: &Settings,
        ru: Layout,
    ) -> (&'a str, String, Change) {
        let word = text.rsplit(char::is_whitespace).next().unwrap_or_default();
        // Whole spans are personal rules too. Protect a partial word from
        // instant switching while it can still complete a saved rule.
        if !cfg.words.is_empty() || !cfg.replacements.is_empty() {
            let starts = std::iter::once(0).chain(
                text.match_indices(char::is_whitespace)
                    .map(|(i, c)| i + c.len()),
            );
            for start in starts {
                let raw = &text[start..];
                if raw.is_empty() || raw.len() > 512 {
                    continue;
                }
                let key = raw.to_lowercase();
                if cfg.words.contains(&key) {
                    return (raw, raw.to_owned(), Change::None);
                }
                if let Some(value) = cfg.replacements.get(&key) {
                    if !boundary {
                        return (raw, raw.to_owned(), Change::None);
                    }
                    let out = super::words::personal_case(raw, value, ru);
                    let kind = if layout::direction(raw, ru) != layout::direction(&out, ru) {
                        Change::Auto
                    } else {
                        Change::Typo
                    };
                    return (raw, out, kind);
                }
                if !boundary
                    && (cfg
                        .words
                        .range(key.clone()..)
                        .next()
                        .is_some_and(|k| k.starts_with(&key))
                        || cfg
                            .replacements
                            .range(key.clone()..)
                            .next()
                            .is_some_and(|(k, _)| k.starts_with(&key)))
                {
                    return (raw, raw.to_owned(), Change::None);
                }
            }
        }
        if (boundary || cfg.instant)
            && word.len() <= 192
            && let Some((raw, out)) = self.decode(text, boundary, cfg, ru)
        {
            return (raw, out, Change::Auto);
        }
        let (out, change) = self.correct(word, boundary, cfg, ru);
        (word, out, change)
    }
}
