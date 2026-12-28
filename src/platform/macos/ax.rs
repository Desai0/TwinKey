//! Bounded editing through Accessibility. No whole-field value requests,
//! simulated backspaces, or pasteboard fallback for unsupported controls.
use super::{Action, Trigger, gestures, source};
use crate::platform::mac_edit::{self, Method};
use objc2_application_services::{AXError, AXUIElement, AXValue, AXValueType};
use objc2_core_foundation::{
    CFArray, CFAttributedString, CFBoolean, CFRange, CFRetained, CFString, CFType,
};
use objc2_core_graphics::{CGEvent, CGEventField, CGEventFlags};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ptr::{self, NonNull};

const RANGE: &str = "AXSelectedTextRange";
const SELECTED: &str = "AXSelectedText";
const CONTEXT_UNITS: isize = 128;
const MAX_SELECTION_UNITS: isize = 65_536;

fn copy_value(
    copy: impl FnOnce(NonNull<*const CFType>) -> AXError,
) -> Result<CFRetained<CFType>, AXError> {
    let mut value = ptr::null();
    let status = copy(NonNull::from(&mut value));
    if status != AXError::Success {
        return Err(status);
    }
    let pointer = NonNull::new(value.cast_mut()).ok_or(AXError::NoValue)?;
    // Both AX Copy operations below transfer one retain count.
    Ok(unsafe { CFRetained::from_raw(pointer) })
}

fn attr(field: &AXUIElement, name: &str) -> Result<CFRetained<CFType>, AXError> {
    let name = CFString::from_str(name);
    copy_value(|out| unsafe { field.copy_attribute_value(&name, out) })
}

fn writable(field: &AXUIElement, attribute: &str) -> bool {
    let name = CFString::from_str(attribute);
    let mut settable = 0;
    let status = unsafe { field.is_attribute_settable(&name, NonNull::from(&mut settable)) };
    status == AXError::Success && settable != 0
}

fn focused(system: &AXUIElement) -> Option<CFRetained<AXUIElement>> {
    attr(system, "AXFocusedUIElement").ok()?.downcast().ok()
}

fn editable(field: &AXUIElement) -> bool {
    let role = attr(field, "AXRole")
        .ok()
        .and_then(|v| v.downcast::<CFString>().ok());
    if !matches!(
        role.map(|v| v.to_string()).as_deref(),
        Some("AXTextField" | "AXTextArea" | "AXComboBox")
    ) {
        return false;
    }
    // Only tolerate missing optional metadata. Fail closed on timeouts,
    // transient failures, malformed values or password/protected roles.
    match attr(field, "AXSubrole") {
        Ok(v) => {
            let Ok(subrole) = v.downcast::<CFString>() else {
                return false;
            };
            let name = subrole.to_string().to_lowercase();
            if name.contains("secure") || name.contains("password") {
                return false;
            }
        }
        Err(AXError::AttributeUnsupported | AXError::NoValue) => {}
        Err(_) => return false,
    }
    match attr(field, "AXProtectedContent") {
        Ok(v) if v.downcast_ref::<CFBoolean>().is_some_and(|p| !p.value()) => {}
        Err(AXError::AttributeUnsupported | AXError::NoValue) => {}
        _ => return false,
    }
    match attr(field, "AXSelectedTextRanges") {
        Ok(v)
            if v.downcast_ref::<CFArray>()
                .is_some_and(|ranges| ranges.count() <= 1) => {}
        Err(AXError::AttributeUnsupported | AXError::NoValue) => {}
        _ => return false,
    }
    true
}

fn selected_range(field: &AXUIElement) -> Option<CFRange> {
    let value = attr(field, RANGE).ok()?.downcast::<AXValue>().ok()?;
    let mut range = CFRange::new(0, 0);
    // The pointer designates initialized storage of the exact requested type.
    let ok = unsafe { value.value(AXValueType::CFRange, NonNull::from(&mut range).cast()) };
    (ok && range.location >= 0
        && range.length >= 0
        && range.location.checked_add(range.length).is_some())
    .then_some(range)
}

fn range_value(mut range: CFRange) -> Option<CFRetained<AXValue>> {
    // AXValueCreate copies the CFRange before returning.
    unsafe { AXValue::new(AXValueType::CFRange, NonNull::from(&mut range).cast()) }
}

fn set_range(field: &AXUIElement, range: CFRange) -> bool {
    let Some(value) = range_value(range) else {
        return false;
    };
    unsafe { field.set_attribute_value(&CFString::from_str(RANGE), &value) == AXError::Success }
}

fn read(field: &AXUIElement, range: CFRange, selected: bool) -> Option<String> {
    if range.length == 0 {
        return Some(String::new());
    }
    let plain = || {
        let value = range_value(range)?;
        let get = |name| {
            let name = CFString::from_str(name);
            copy_value(|out| unsafe {
                field.copy_parameterized_attribute_value(&name, &value, out)
            })
            .ok()
        };
        get("AXStringForRange")
            .and_then(|v| v.downcast::<CFString>().ok())
            .or_else(|| {
                get("AXAttributedStringForRange")?
                    .downcast::<CFAttributedString>()
                    .ok()?
                    .string()
            })
    };
    let text = if selected {
        attr(field, SELECTED)
            .ok()
            .and_then(|v| v.downcast::<CFString>().ok())
            .or_else(plain)?
    } else {
        plain()?
    };
    if text.length() != range.length {
        return None;
    }
    let mut units = vec![0u16; range.length as usize];
    // The returned attribute length and destination slice length match.
    unsafe { text.characters(CFRange::new(0, range.length), units.as_mut_ptr()) };
    // A bounded left edge may cut a surrogate pair, never replace that unit.
    let first = usize::from(!selected && (0xDC00..=0xDFFF).contains(&units[0]));
    String::from_utf16(&units[first..]).ok()
}

fn method(field: &AXUIElement) -> Option<Method> {
    let selected = writable(field, SELECTED);
    mac_edit::method(
        writable(field, RANGE),
        selected,
        !selected && writable(field, "AXValue"),
    )
}

struct KeyPair(CFRetained<CGEvent>, CFRetained<CGEvent>);
impl KeyPair {
    fn new(text: &str) -> Option<Self> {
        let units = mac_edit::payload(text)?;
        let make = |pressed| {
            let e = CGEvent::new_keyboard_event(None, 0, pressed)?;
            CGEvent::set_flags(Some(&e), CGEventFlags::empty());
            CGEvent::set_integer_value_field(
                Some(&e),
                CGEventField::EventSourceUserData,
                gestures::OWN_EDIT,
            );
            // Quartz copies these UTF-16 code units before returning.
            unsafe {
                CGEvent::keyboard_set_unicode_string(Some(&e), units.len() as _, units.as_ptr())
            };
            Some(e)
        };
        Some(Self(make(true)?, make(false)?))
    }
    fn post(&self, pid: i32) {
        CGEvent::post_to_pid(pid, Some(&self.0));
        CGEvent::post_to_pid(pid, Some(&self.1));
    }
}

pub(super) struct Editor<'a> {
    method: Method,
    pid: i32,
    system: &'a AXUIElement,
    field: CFRetained<AXUIElement>,
    range: CFRange,
    text: String,
    pub(super) identity: u64,
}

impl<'a> Editor<'a> {
    pub(super) fn capture(
        system: &'a AXUIElement,
        pid: i32,
        trigger: Trigger,
        current: impl Fn() -> bool,
        stage: &mut &'static str,
    ) -> Option<Self> {
        *stage = "Нет активного поля ввода";
        let field = focused(system)?;
        *stage = "Поле недоступно для редактирования или защищено";
        let mut owner = 0;
        if unsafe { field.pid(NonNull::from(&mut owner)) } != AXError::Success
            || owner != pid
            || source::secure_input()
            || !editable(&field)
        {
            return None;
        }
        *stage = "Редактор не разрешил изменение выделения или текста";
        let method = method(&field)?;
        *stage = "Не удалось определить позицию курсора";
        let range = selected_range(&field)?;
        let selected = range.length > 0;
        if selected && (trigger != Trigger::Convert || range.length > MAX_SELECTION_UNITS) {
            return None;
        }
        let requested = if selected {
            range
        } else {
            let units = range.location.min(CONTEXT_UNITS);
            CFRange::new(range.location - units, units)
        };
        if !current() || focused(system).as_deref() != Some(&*field) || !current() {
            return None;
        }
        *stage = "Не удалось прочитать фрагмент у курсора";
        let text = read(&field, requested, selected)?;
        if !selected && requested.location != 0 && !text.trim_end().contains(char::is_whitespace) {
            // A bounded context cannot safely rewrite a fragment of a long token.
            return None;
        }
        let mut identity = DefaultHasher::new();
        owner.hash(&mut identity);
        field.hash(&mut identity);
        Some(Self {
            method,
            pid,
            system,
            field,
            range,
            text,
            identity: identity.finish(),
        })
    }

    pub(super) fn parts(&self) -> (&str, &str) {
        if self.range.length > 0 {
            ("", &self.text)
        } else {
            (&self.text, "")
        }
    }

    fn focused(&self) -> bool {
        !source::secure_input() && focused(self.system).as_deref() == Some(&*self.field)
    }

    pub(super) fn replace(
        &self,
        action: &Action,
        current: impl Fn() -> bool,
        stage: &mut &'static str,
    ) -> bool {
        *stage = "Нельзя выделить фрагмент для правки";
        let field = &self.field;
        let selected = self.range.length > 0;
        let Some((range, expected)) = target(self.range, &self.text, action.delete) else {
            return false;
        };
        let keys = if self.method == Method::Unicode {
            *stage = "Замена не помещается в одно событие ввода";
            let Some(keys) = KeyPair::new(&action.insert) else {
                return false;
            };
            Some(keys)
        } else {
            None
        };
        *stage = "Редактор изменился или не принял выделение";
        let replacement = CFString::from_str(&action.insert);
        let attribute = CFString::from_str(SELECTED);
        if !current()
            || !self.focused()
            || !editable(field)
            || method(field) != Some(self.method)
            || selected_range(field) != Some(self.range)
            || read(field, range, selected).as_deref() != Some(expected)
            || !current()
            || (!selected && !set_range(field, range))
        {
            return false;
        }
        // Confirm the editor honored the requested selection. If focus or
        // user activity changed while AX was busy, never write stale text.
        let written = current()
            && selected_range(field) == Some(range)
            && read(field, range, true).as_deref() == Some(expected)
            && self.focused()
            && current()
            && if let Some(keys) = keys {
                // Only post to the confirmed editor process. Never replay a
                // timed-out operation or fall back to rewriting the whole draft.
                *stage = "Редактор не подтвердил ввод исправления";
                keys.post(self.pid);
                let inserted = CFRange::new(range.location, replacement.length());
                let mut confirmed = false;
                for _ in 0..12 {
                    std::thread::sleep(std::time::Duration::from_millis(6));
                    if !current() || !self.focused() {
                        break;
                    }
                    let Some(now) = selected_range(field) else {
                        break;
                    };
                    if (now == inserted
                        || (now.length == 0
                            && range.location.checked_add(inserted.length) == Some(now.location)))
                        && read(field, inserted, false).as_deref() == Some(action.insert.as_str())
                    {
                        confirmed = true;
                        break;
                    }
                }
                confirmed
            } else {
                unsafe { field.set_attribute_value(&attribute, &replacement) == AXError::Success }
            };
        if !written {
            if !selected
                && self.focused()
                && selected_range(field) == Some(range)
                && read(field, range, true).as_deref() == Some(expected)
            {
                set_range(field, self.range);
            }
            return false;
        }
        if self.focused() && current() {
            let length = replacement.length();
            // Preserve explicit selections so another manual action can undo.
            if let Some(end) = range.location.checked_add(length) {
                let inserted = CFRange::new(range.location, length);
                let caret = CFRange::new(end, 0);
                let desired = if selected { inserted } else { caret };
                if let Some(now) = selected_range(field)
                    && current()
                {
                    if now != inserted && now != caret {
                        return false;
                    }
                    if let Some(actual) = read(field, inserted, now == inserted)
                        && actual != action.insert
                    {
                        return false;
                    }
                    if now != desired
                        && current()
                        && self.focused()
                        && selected_range(field) == Some(now)
                    {
                        set_range(field, desired);
                    }
                }
            }
        }
        true
    }
}

fn target(range: CFRange, text: &str, count: usize) -> Option<(CFRange, &str)> {
    // Rust counts Unicode scalars, Cocoa uses UTF-16 offsets.
    let (index, _) = text.char_indices().rev().nth(count.checked_sub(1)?)?;
    let expected = &text[index..];
    let units = expected.encode_utf16().count() as isize;
    if range.length != 0 {
        return (index == 0 && units == range.length).then_some((range, expected));
    }
    (units <= range.location).then(|| (CFRange::new(range.location - units, units), expected))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacement_offsets_count_scalars_without_splitting_surrogates() {
        let (r, changed) = target(CFRange::new(98, 0), "🚀a🎵б ", 4).unwrap();
        assert_eq!(r, CFRange::new(93, 5));
        assert_eq!(changed.encode_utf16().count(), 5);
        assert!(target(CFRange::new(2, 0), "🎵б", 2).is_none());
    }

    #[test]
    fn selection_is_all_or_nothing() {
        let selection = CFRange::new(43, 3);
        assert!(target(selection, "я🙂", 1).is_none());
        assert!(target(selection, "я🙂", 3).is_none());
        assert_eq!(target(selection, "я🙂", 2).unwrap().0, selection);
    }
}
