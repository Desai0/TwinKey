use crate::platform::Layout;

const US: &str = "qwertyuiop[]asdfghjkl;'zxcvbnm,.";
const RU: &str = "йцукенгшщзхъфывапролджэячсмитьбю";
const SHIFT: &str = "QWERTYUIOP{}ASDFGHJKL:\"ZXCVBNM<>";
const CAPITAL: &str = "ЙЦУКЕНГШЩЗХЪФЫВАПРОЛДЖЭЯЧСМИТЬБЮ";

pub fn cyr(c: char) -> bool {
    matches!(c, 'а'..='я'|'А'..='Я'|'ё'|'Ё')
}
pub fn direction(text: &str, russian: Layout) -> Layout {
    let (mut en, mut ru) = (0, 0);
    for c in text.chars() {
        en += usize::from(c.is_ascii_alphabetic());
        ru += usize::from(cyr(c));
    }
    if en > ru {
        Layout::En
    } else if ru > en {
        russian
    } else {
        Layout::Other
    }
}
pub fn opposite(layout: Layout, russian: Layout) -> Layout {
    match layout {
        Layout::En => russian,
        Layout::Ru | Layout::RuMac => Layout::En,
        _ => Layout::Other,
    }
}

fn key(c: char, from: Layout, ru: Layout) -> char {
    let extra = if ru == Layout::RuMac {
        ("\\|@#$%^&*", "ёЁ\"№%:,.;")
    } else {
        ("\u{60}~@#$^&/?|", "ёЁ\"№;:?.,/")
    };
    for (us, russian) in [(US, RU), (SHIFT, CAPITAL), extra] {
        let (source, dest) = if from == Layout::En {
            (us, russian)
        } else {
            (russian, us)
        };
        if let Some(i) = source.chars().position(|k| k == c) {
            return dest.chars().nth(i).unwrap_or(c);
        }
    }
    c
}

pub fn flip(text: &str, from: Layout, ru: Layout) -> String {
    text.chars()
        .map(|c| {
            let source = if c.is_ascii_alphabetic() {
                Layout::En
            } else if cyr(c) {
                ru
            } else {
                from
            };
            key(c, source, ru)
        })
        .collect()
}

// The first Shift of a double tap may already have changed the OS layout.
// For punctuation, use evidence from the keyboard tables before falling back
// to the active layout. Standalone straight quotes use the Shift+2 pair.
pub(super) fn symbol_source(text: &str, ru: Layout) -> Layout {
    let mut source = Layout::Other;
    for c in text.chars().filter(|c| !c.is_whitespace()) {
        if c.is_alphanumeric() {
            return Layout::Other;
        }
        let hint = match (key(c, Layout::En, ru) != c, key(c, ru, ru) != c) {
            (true, false) => Layout::En,
            (false, true) => ru,
            _ if c == '"' => ru,
            _ => continue,
        };
        if source != Layout::Other && source != hint {
            return Layout::Other;
        }
        source = hint;
    }
    source
}

const QUOTES: [char; 8] = ['"', '«', '»', '“', '”', '„', '‘', '’'];

// Leave opening punctuation outside the editor's replacement range. The
// closing quote can still be to the right of the caret and absent from text.
pub(super) fn manual_span(token: &str) -> &str {
    let Some(last_letter) = token.rfind(char::is_alphabetic) else {
        return token;
    };
    let start = token[..last_letter]
        .rmatch_indices(QUOTES)
        .next()
        .map_or(0, |(index, quote)| index + quote.len());
    &token[start..]
}

pub fn manual(text: &str, ru: Layout, current: Layout) -> String {
    let mut result = String::new();
    for token in text.split_inclusive(char::is_whitespace) {
        let word = token.trim_end();
        let mut from = direction(word, ru);
        if from == Layout::Other {
            from = symbol_source(word, ru);
            if from == Layout::Other {
                from = current;
            }
        }
        if word.contains(char::is_alphabetic) && word.contains(QUOTES) {
            // Double quotes around a word are delimiters. A bare apostrophe
            // remains a key for э, e.g. 'nj becomes это.
            let mut rest = word;
            while let Some((i, quote)) = rest.match_indices(QUOTES).next() {
                result.push_str(&flip(&rest[..i], from, ru));
                result.push_str(quote);
                rest = &rest[i + quote.len()..];
            }
            if rest.chars().any(char::is_alphabetic) {
                result.push_str(&flip(rest, from, ru));
            } else {
                result.push_str(rest);
            }
        } else {
            result.push_str(&flip(word, from, ru));
        }
        result.push_str(&token[word.len()..]);
    }
    result
}
