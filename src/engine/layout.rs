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

pub fn manual(text: &str, ru: Layout, current: Layout) -> String {
    let mut result = String::new();
    for token in text.split_inclusive(char::is_whitespace) {
        let layout = direction(token, ru);
        result.push_str(&flip(
            token,
            if layout == Layout::Other {
                current
            } else {
                layout
            },
            ru,
        ));
    }
    result
}
