//! Choose an editing strategy from Accessibility capabilities.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Method {
    Direct,
    Unicode,
}
pub(super) fn method(range: bool, selected: bool, value: bool) -> Option<Method> {
    if !range {
        None
    } else if selected {
        Some(Method::Direct)
    } else if value {
        Some(Method::Unicode)
    } else {
        None
    }
}
// Keep each edit in a single event. Never synthesize navigation or Enter.
pub(super) fn payload(text: &str) -> Option<Vec<u16>> {
    if text.is_empty()
        || text
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
    {
        return None;
    }
    let units: Vec<_> = text.encode_utf16().take(21).collect();
    (units.len() <= 20).then_some(units)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn editing_requires_selection_and_a_writable_text_target() {
        for selected in [true, false] {
            for value in [true, false] {
                assert_eq!(method(false, selected, value), None);
                let expected = if selected {
                    Some(Method::Direct)
                } else {
                    value.then_some(Method::Unicode)
                };
                assert_eq!(method(true, selected, value), expected);
            }
        }
    }
    #[test]
    fn a_single_event_preserves_unicode_or_declines_the_entire_edit() {
        for value in ["Я тут ".to_owned(), "🙂".repeat(10)] {
            assert_eq!(
                String::from_utf16(&payload(&value).unwrap()).unwrap(),
                value
            );
        }
        for value in ["", "a\n", "a\r", "a\t", "\u{2028}", &"🙂".repeat(11)] {
            assert!(payload(value).is_none());
        }
    }
}
