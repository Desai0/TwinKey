//! Text is obtained from the editing control, never reconstructed from keys.
//! UI Automation's TextPattern supports ranges, not atomic writes. Prefer
//! EM_REPLACESEL where available. For other providers validate the suffix
//! without changing the selection, then dispatch a single input batch.
use super::{Target, Trigger};
use crate::platform::Action;
use ::windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    System::Variant::{VARIANT, VT_BOOL},
    UI::{
        Accessibility::{
            IUIAutomation2, IUIAutomationElement, IUIAutomationTextPattern, IUIAutomationTextRange,
            IUIAutomationValuePattern, TextPatternRangeEndpoint_End as END,
            TextPatternRangeEndpoint_Start as START, TextUnit_Character, UIA_DocumentControlTypeId,
            UIA_EditControlTypeId, UIA_IsPasswordPropertyId, UIA_IsReadOnlyAttributeId,
            UIA_TextPatternId, UIA_ValuePatternId,
        },
        Controls::{EM_GETLIMITTEXT, EM_GETPASSWORDCHAR, EM_REPLACESEL},
        Input::KeyboardAndMouse::{
            GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
            KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, VIRTUAL_KEY, VK_LEFT, VK_SHIFT,
        },
        WindowsAndMessaging::{
            ES_AUTOHSCROLL, ES_MULTILINE, ES_NUMBER, ES_PASSWORD, ES_READONLY, GWL_STYLE,
            GetClassNameW, GetWindowLongW, IsWindowUnicode, SMTO_ABORTIFHUNG, SMTO_ERRORONEXIT,
            SendMessageTimeoutW, WM_GETTEXTLENGTH,
        },
    },
};

const CONTEXT: i32 = 128;
const MAX_SELECTION: usize = 4096;

/// Distinct web inputs may share the same HWND. Keep an element identity,
/// not a text snapshot, between events so undo can't cross between fields.
#[derive(Default)]
pub(super) struct Identity {
    previous: Option<IUIAutomationElement>,
    serial: u64,
}

impl Identity {
    pub(super) fn identify(&mut self, automation: &IUIAutomation2, range: &Range) -> u64 {
        if !self.previous.as_ref().is_some_and(|last| unsafe {
            automation
                .CompareElements(last, &range.element)
                .is_ok_and(|v| v.as_bool())
        }) {
            self.serial = self.serial.wrapping_add(1);
            self.previous = Some(range.element.clone());
        }
        self.serial
    }
}

pub(super) struct Range {
    element: IUIAutomationElement,
    pattern: IUIAutomationTextPattern,
    caret: IUIAutomationTextRange,
    native: Option<HWND>,
    pub(super) before: String,
    pub(super) selection: String,
}

fn boolean(value: VARIANT) -> Option<bool> {
    (value.vt() == VT_BOOL).then(|| bool::try_from(&value).ok())?
}

fn unprotected(element: &IUIAutomationElement) -> bool {
    unsafe {
        // Suppress UIA's implicit default false for unsupported properties.
        element
            .GetCurrentPropertyValueEx(UIA_IsPasswordPropertyId, true)
            .ok()
            .and_then(boolean)
            == Some(false)
            && element.CurrentIsEnabled().is_ok_and(|v| v.as_bool())
    }
}

fn selected(pattern: &IUIAutomationTextPattern) -> Option<IUIAutomationTextRange> {
    unsafe {
        let selection = pattern.GetSelection().ok()?;
        if selection.Length().ok()? != 1 {
            return None;
        }
        selection.GetElement(0).ok()
    }
}

fn bounded_text(range: &IUIAutomationTextRange, limit: usize) -> Option<String> {
    let value = unsafe { range.GetText(limit as i32 + 1).ok()? };
    if value.len() > limit || value.contains(&0) {
        return None;
    }
    String::from_utf16(&value).ok()
}

fn writable(element: &IUIAutomationElement, range: &IUIAutomationTextRange) -> bool {
    unsafe {
        if let Some(read_only) = range
            .GetAttributeValue(UIA_IsReadOnlyAttributeId)
            .ok()
            .and_then(boolean)
        {
            return !read_only;
        }
        element
            .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
            .and_then(|v| v.CurrentIsReadOnly())
            .is_ok_and(|v| !v.as_bool())
    }
}

impl Range {
    pub(super) fn focused(
        automation: &IUIAutomation2,
        target: Target,
        trigger: Trigger,
    ) -> Option<Self> {
        unsafe {
            let element = automation.GetFocusedElement().ok()?;
            if !element.CurrentHasKeyboardFocus().ok()?.as_bool()
                || element.CurrentProcessId().ok()? as u32 != target.process
            {
                return None;
            }
            Self::read(element, target.hwnd(), trigger)
        }
    }

    fn read(element: IUIAutomationElement, hwnd: HWND, trigger: Trigger) -> Option<Self> {
        unsafe {
            let kind = element.CurrentControlType().ok()?;
            if (kind != UIA_EditControlTypeId && kind != UIA_DocumentControlTypeId)
                || !unprotected(&element)
            {
                return None;
            }
            let native = (element.CurrentNativeWindowHandle().ok() == Some(hwnd)
                && is_native_edit(hwnd))
            .then_some(hwnd);
            if native.is_some_and(|h| !native_writable(h)) {
                return None;
            }
            let pattern = element
                .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
                .ok()?;
            let caret = selected(&pattern)?;
            if !writable(&element, &caret) {
                return None;
            }
            let mut selection = String::new();
            let mut before = String::new();
            if caret.CompareEndpoints(START, &caret, END).ok()? != 0 {
                if !trigger.converts() {
                    return None;
                }
                selection = bounded_text(&caret, MAX_SELECTION)?;
                if selection.is_empty() {
                    return None;
                }
            } else {
                if !trigger.converts() {
                    // A single character of lookahead prevents rewriting only
                    // the prefix of a word during insertion in the middle.
                    let next = caret.Clone().ok()?;
                    if next.MoveEndpointByUnit(END, TextUnit_Character, 1).ok()? != 0
                        && bounded_text(&next, 2)?.starts_with(char::is_alphanumeric)
                    {
                        return None;
                    }
                }
                let prefix = caret.Clone().ok()?;
                prefix
                    .MoveEndpointByUnit(START, TextUnit_Character, -CONTEXT)
                    .ok()?;
                let text = bounded_text(&prefix, CONTEXT as usize * 2)?;
                let start = text
                    .char_indices()
                    .rev()
                    .nth(CONTEXT as usize - 1)
                    .map_or(0, |(pos, _)| pos);
                before.push_str(&text[start..]);
            }
            Some(Self {
                element,
                pattern,
                caret,
                native,
                before,
                selection,
            })
        }
    }

    fn still_focused(&self, automation: &IUIAutomation2) -> bool {
        unsafe {
            automation
                .GetFocusedElement()
                .and_then(|now| automation.CompareElements(&self.element, &now))
                .is_ok_and(|v| v.as_bool())
                && unprotected(&self.element)
                && self.native.is_none_or(native_writable)
        }
    }

    /// Convert scalar counts to a range at this caret. A provider can move
    /// in grapheme clusters, so the exact contents must also match.
    fn replacement(&self, count: usize) -> Option<(IUIAutomationTextRange, &str)> {
        let current = selected(&self.pattern)?;
        unsafe {
            if count == 0
                || !current.Compare(&self.caret).ok()?.as_bool()
                || !writable(&self.element, &current)
            {
                return None;
            }
            let original = if !self.selection.is_empty() {
                if self.selection.chars().count() != count {
                    return None;
                }
                self.selection.as_str()
            } else {
                let (offset, _) = self.before.char_indices().rev().nth(count - 1)?;
                let movement = -(count as i32);
                if current
                    .MoveEndpointByUnit(START, TextUnit_Character, movement)
                    .ok()?
                    != movement
                {
                    return None;
                }
                &self.before[offset..]
            };
            (bounded_text(&current, original.encode_utf16().count())? == original)
                .then_some((current, original))
        }
    }

    pub(super) fn replace(
        self,
        automation: &IUIAutomation2,
        target: Target,
        action: &Action,
        valid: impl Fn() -> bool,
    ) -> bool {
        self.commit(target.hwnd(), action, valid, || {
            self.still_focused(automation)
        })
    }

    fn commit(
        &self,
        target: HWND,
        action: &Action,
        valid: impl Fn() -> bool,
        focused: impl Fn() -> bool,
    ) -> bool {
        if !valid() || !focused() {
            return false;
        }
        let Some((replacement, original)) = self.replacement(action.delete) else {
            return false;
        };
        let insert = &action.insert;
        let new_len = insert.encode_utf16().count();
        let old_len = original.encode_utf16().count();
        if insert.is_empty()
            || insert.contains('\0')
            || new_len > MAX_SELECTION
            || (self.native.is_none() && insert.contains(char::is_control))
            || self
                .native
                .is_some_and(|hwnd| hwnd != target || !has_capacity(hwnd, old_len, new_len))
        {
            return false;
        }
        if !valid() || !focused() || !valid() {
            return false;
        }
        let was_collapsed = self.selection.is_empty();
        if self.native.is_none() {
            // UIA Select on a remote editor can be asynchronous. Never
            // expose a selection while waiting for another UIA round trip.
            let Some(input) = replacement_input(was_collapsed.then_some(original), insert) else {
                return false;
            };
            if self.replacement(action.delete).is_none()
                || !valid()
                || unsafe { GetAsyncKeyState(VK_SHIFT.0.into()) < 0 }
            {
                return false;
            }
            return super::gestures::send_edit(&input, valid);
        }
        if was_collapsed && unsafe { replacement.Select().is_err() } {
            return false;
        }
        let selected_exactly = || {
            selected(&self.pattern).is_some_and(|now| unsafe {
                now.Compare(&replacement).is_ok_and(|v| v.as_bool())
                    && bounded_text(&now, old_len).as_deref() == Some(original)
            })
        };
        if valid() && selected_exactly() && valid() && replace_native(target, insert) {
            return true;
        }
        // A new keystroke invalidates the edit, not the obligation to
        // restore our selection. Never disturb a user's own selection.
        if was_collapsed && selected_exactly() {
            unsafe {
                let _ = self.caret.Select();
            }
        }
        false
    }
}

fn is_native_edit(hwnd: HWND) -> bool {
    let mut name = [0u16; 64];
    unsafe {
        let len = GetClassNameW(hwnd, &mut name);
        let class = String::from_utf16_lossy(&name[..len as usize]).to_ascii_lowercase();
        IsWindowUnicode(hwnd).as_bool()
            && matches!(
                class.as_str(),
                "edit" | "richedit20w" | "richedit50w" | "richeditd2d" | "richeditd2dpt"
            )
    }
}

fn native_writable(hwnd: HWND) -> bool {
    let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) };
    // A fixed-width single-line control can truncate a replacement based
    // on glyph widths, even when both words have the same number of letters.
    style & (ES_PASSWORD | ES_READONLY | ES_NUMBER) == 0
        && style & (ES_AUTOHSCROLL | ES_MULTILINE) != 0
        && query(hwnd, EM_GETPASSWORDCHAR) == Some(0)
}

fn has_capacity(hwnd: HWND, old: usize, new: usize) -> bool {
    let Some((length, limit)) = query(hwnd, WM_GETTEXTLENGTH).zip(query(hwnd, EM_GETLIMITTEXT))
    else {
        return false;
    };
    length
        .checked_sub(old)
        .and_then(|n| n.checked_add(new))
        .is_some_and(|n| n <= limit)
}

fn query(hwnd: HWND, message: u32) -> Option<usize> {
    let mut result = 0;
    unsafe {
        (SendMessageTimeoutW(
            hwnd,
            message,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
            80,
            Some(&mut result),
        )
        .0 != 0)
            .then_some(result)
    }
}

fn replace_native(hwnd: HWND, insert: &str) -> bool {
    let text = insert.encode_utf16().chain([0]).collect::<Vec<_>>();
    // EM_REPLACESEL is a marshalled system message. TRUE keeps native undo.
    unsafe {
        SendMessageTimeoutW(
            hwnd,
            EM_REPLACESEL,
            WPARAM(1),
            LPARAM(text.as_ptr() as isize),
            SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
            120,
            None,
        )
        .0 != 0
    }
}

fn replacement_input(suffix: Option<&str>, text: &str) -> Option<Vec<INPUT>> {
    let mut input = Vec::with_capacity(text.len() * 2);
    if let Some(s) = suffix {
        // Only use cursor steps for simple LTR text. Never traverse
        // embedded objects, line breaks or multi-scalar graphemes.
        if s.is_empty() || s.chars().count() > CONTEXT as usize ||
            !s.chars().all(|c| matches!(c, ' '..='~' | '\u{a0}' | 'А'..='я' | 'Ё' | 'ё' | '«' | '»' | '—' | '–' | '…' | '“' | '”' | '’')) {
            return None;
        }
        let mut key = |vk: VIRTUAL_KEY, flags| {
            input.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk,
                        dwFlags: flags,
                        ..Default::default()
                    },
                },
            })
        };
        key(VK_SHIFT, Default::default());
        for _ in s.chars() {
            key(VK_LEFT, KEYEVENTF_EXTENDEDKEY);
            key(VK_LEFT, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP);
        }
        key(VK_SHIFT, KEYEVENTF_KEYUP);
    }
    for unit in text.encode_utf16() {
        for flags in [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP] {
            input.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wScan: unit,
                        dwFlags: flags,
                        ..Default::default()
                    },
                },
            });
        }
    }
    Some(input)
}

#[cfg(test)]
#[path = "edit_test.rs"]
mod edit_test;
