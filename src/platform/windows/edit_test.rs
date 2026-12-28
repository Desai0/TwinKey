//! This test owns a hidden, non-activating EDIT. It never uses the foreground
//! window, registers input hooks, posts keyboard events, or changes the HKL.
use super::*;
use ::windows::Win32::{
    Foundation::FreeLibrary,
    System::{
        Com::*,
        LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
        Threading::GetCurrentThreadId,
    },
    UI::{
        Accessibility::CUIAutomation8,
        Controls::{EM_SETLIMITTEXT, EM_SETSEL, EM_UNDO},
        WindowsAndMessaging::*,
    },
};
use ::windows::core::{PCWSTR, w};
use std::thread;

struct HiddenEdit {
    hwnd: HWND,
    thread_id: u32,
    owner: Option<thread::JoinHandle<()>>,
}

impl HiddenEdit {
    fn new(text: &str, style: i32) -> Self {
        Self::create(text, style, false)
    }

    fn create(text: &str, style: i32, rich: bool) -> Self {
        let initial: Vec<_> = text.encode_utf16().chain([0]).collect();
        let (sender, receiver) = std::sync::mpsc::channel();
        let owner = thread::spawn(move || unsafe {
            let parent = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                w!("STATIC"),
                w!(""),
                WS_POPUP,
                0,
                0,
                320,
                70,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let lib = rich.then(|| {
                LoadLibraryExW(w!("msftedit.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).unwrap()
            });
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                if rich { w!("RICHEDIT50W") } else { w!("EDIT") },
                PCWSTR(initial.as_ptr()),
                WS_CHILD | WINDOW_STYLE((style | ES_AUTOHSCROLL) as u32),
                0,
                0,
                300,
                40,
                Some(parent),
                None,
                None,
                None,
            )
            .unwrap();
            sender
                .send((hwnd.0 as usize, GetCurrentThreadId()))
                .unwrap();
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                DispatchMessageW(&msg);
            }
            DestroyWindow(parent).unwrap();
            if let Some(module) = lib {
                FreeLibrary(module).unwrap();
            }
        });
        let (hwnd, thread_id) = receiver.recv().unwrap();
        Self {
            hwnd: HWND(hwnd as _),
            thread_id,
            owner: Some(owner),
        }
    }

    fn select(&self, start: usize, end: usize) {
        unsafe {
            SendMessageW(
                self.hwnd,
                EM_SETSEL,
                Some(WPARAM(start)),
                Some(LPARAM(end as isize)),
            );
        }
    }

    fn read(&self, uia: &IUIAutomation2, trigger: Trigger) -> Option<Range> {
        Range::read(
            unsafe { uia.ElementFromHandle(self.hwnd).unwrap() },
            self.hwnd,
            trigger,
        )
    }
}

impl Drop for HiddenEdit {
    fn drop(&mut self) {
        unsafe {
            PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0)).unwrap();
        }
        self.owner.take().unwrap().join().unwrap();
    }
}

fn with_automation(run: impl FnOnce(&IUIAutomation2)) {
    static UIA: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = UIA.lock().unwrap_or_else(|e| e.into_inner());
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).unwrap();
        let uia: IUIAutomation2 =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).unwrap();
        uia.SetAutoSetFocus(false).unwrap();
        run(&uia);
        drop(uia);
        CoUninitialize();
    }
}

#[test]
fn keyboard_batch_replaces_only_the_validated_suffix_or_explicit_selection() {
    with_automation(|uia| {
        for suffix in [Some("ghbdtn "), None] {
            let prefix = "до 🌳 ";
            let edit = HiddenEdit::new(&format!("{prefix}ghbdtn после"), 0);
            let end = prefix.encode_utf16().count() + 7;
            let mut start = if suffix.is_some() { end } else { end - 7 };
            edit.select(start, end);
            let mut shift = false;
            // Replay on the owned hidden EDIT without sending system input.
            for input in replacement_input(suffix, "привет ").unwrap() {
                let key = unsafe { input.Anonymous.ki };
                let down = !key.dwFlags.contains(KEYEVENTF_KEYUP);
                if key.wVk == VK_SHIFT {
                    shift = down;
                } else if down && key.wVk == VK_LEFT {
                    assert!(shift);
                    start -= 1;
                    edit.select(start, end);
                } else if down {
                    assert!(!shift && key.dwFlags.contains(KEYEVENTF_UNICODE));
                    unsafe {
                        SendMessageW(edit.hwnd, WM_CHAR, Some(WPARAM(key.wScan as usize)), None);
                    }
                }
            }
            assert!(!shift);
            edit.select(0, usize::MAX);
            assert_eq!(
                edit.read(uia, Trigger::Convert).unwrap().selection,
                format!("{prefix}привет после")
            );
        }
        for s in ["a\u{301}", "a\nb", "👨‍👦", "a\u{202e}b"] {
            assert!(replacement_input(Some(s), "x").is_none());
        }
    });
}

#[test]
fn interrupted_auto_edit_leaves_caret_ready_for_continued_typing() {
    with_automation(|uia| {
        for rich in [false, true] {
            for prefix in ["", "Текст 🌳 "] {
                let initial = format!("{prefix}ghbdtn");
                let end = initial.encode_utf16().count();
                let edit = HiddenEdit::create(&initial, 0, rich);
                edit.select(end, end);
                let range = edit.read(uia, Trigger::Input).unwrap();
                let action = Action {
                    delete: 6,
                    insert: "привет".into(),
                    ..Default::default()
                };
                // Invalidate the event as soon as the editor exposes a selection.
                let valid = || unsafe {
                    selected(&range.pattern)
                        .unwrap()
                        .Compare(&range.caret)
                        .unwrap()
                        .as_bool()
                };
                assert!(!range.commit(edit.hwnd, &action, valid, || true));
                assert!(replace_native(edit.hwnd, "!"));
                edit.select(0, usize::MAX);
                assert_eq!(
                    edit.read(uia, Trigger::Convert).unwrap().selection,
                    format!("{initial}!")
                );
            }
        }
    });
}

#[test]
fn edit_keeps_unicode_prefix_supports_undo_and_rejects_stale_or_protected_ranges() {
    with_automation(exercise_edit);
}

fn exercise_edit(uia: &IUIAutomation2) {
    let prefix = format!("{} 🌳 ", "ф".repeat(CONTEXT as usize + 8));
    let suffix = "ghbdtn ";
    let original = format!("{prefix}{suffix}");
    let len = original.encode_utf16().count();
    let edit = HiddenEdit::new(&original, 0);
    edit.select(len, len);
    let range = edit.read(uia, Trigger::Boundary).unwrap();
    assert_eq!(range.native, Some(edit.hwnd));
    assert!(range.before.chars().count() <= CONTEXT as usize);
    assert!(original.ends_with(&range.before));

    let action = Action {
        delete: suffix.chars().count(),
        insert: "Привет! ".into(),
        ..Default::default()
    };
    assert!(!range.commit(edit.hwnd, &action, || false, || true));
    unsafe {
        SendMessageW(edit.hwnd, EM_SETLIMITTEXT, Some(WPARAM(len)), None);
    }
    assert!(!range.commit(edit.hwnd, &action, || true, || true));
    unsafe {
        SendMessageW(edit.hwnd, EM_SETLIMITTEXT, Some(WPARAM(len + 1)), None);
    }
    assert!(range.commit(edit.hwnd, &action, || true, || true));
    edit.select(0, usize::MAX);
    assert!(edit.read(uia, Trigger::Input).is_none());
    let highlighted = edit.read(uia, Trigger::Convert).unwrap();
    assert_eq!(highlighted.selection, format!("{prefix}{}", action.insert));
    assert!(highlighted.replacement(action.delete).is_none());
    unsafe {
        SendMessageW(edit.hwnd, EM_UNDO, None, None);
    }
    edit.select(0, usize::MAX);
    assert_eq!(
        edit.read(uia, Trigger::Convert).unwrap().selection,
        original
    );
    edit.select(1, 1);
    assert!(edit.read(uia, Trigger::Input).is_none());
    assert!(range.replacement(action.delete).is_none());

    for style in [ES_PASSWORD, ES_READONLY] {
        let blocked = HiddenEdit::new(suffix, style);
        blocked.select(0, usize::MAX);
        assert!(blocked.read(uia, Trigger::Convert).is_none());
    }
    let long = HiddenEdit::new(&"q".repeat(MAX_SELECTION + 1), 0);
    long.select(0, usize::MAX);
    assert!(long.read(uia, Trigger::Convert).is_none());
}

#[test]
fn focused_word_correction_and_manual_undo_round_trip_through_native_edit() {
    use crate::{
        config::Settings,
        engine::Rules,
        platform::{Change, Layout, Runtime, Snapshot},
    };
    with_automation(|uia| {
        let app = "test-editor.exe";
        for (input, undo) in [
            ("🌳 ghbdtn ", Trigger::Convert),
            ("🌳 Z nen ", Trigger::Convert),
            ("🌳 Ns nfv! ", Trigger::Convert),
            ("🌳 ghbdtn ", Trigger::Reject),
            ("🌳 Z nen ", Trigger::Reject),
        ] {
            for edit in [
                HiddenEdit::new(input, 0),
                HiddenEdit::create(input, ES_MULTILINE, true),
            ] {
                let runtime = Runtime::new(
                    Settings {
                        enabled: true,
                        ..Default::default()
                    },
                    Rules::bundled(),
                    || {},
                );
                let end = input.encode_utf16().count();
                edit.select(end, end);
                let mut identity = Identity::default();
                let mut apply = |trigger, layout| {
                    assert!(runtime.allowed(app, trigger));
                    let range = edit.read(uia, trigger).unwrap();
                    // There is no global SendInput fallback in this fixture.
                    assert_eq!(range.native, Some(edit.hwnd));
                    let action = runtime.plan(Snapshot {
                        app,
                        layout,
                        trigger,
                        focus: identity.identify(uia, &range),
                        before: &range.before,
                        selection: &range.selection,
                    });
                    assert!(range.commit(edit.hwnd, &action, || true, || true));
                    runtime.applied(&action);
                    (action.change, action.layout)
                };
                assert_eq!(
                    apply(Trigger::Boundary, Layout::En),
                    (Change::Auto, Some(Layout::Ru))
                );
                let corrected = edit.read(uia, Trigger::Convert).unwrap();
                assert_eq!(
                    corrected.before,
                    crate::engine::manual(input, Layout::Ru, Layout::En)
                );
                assert_eq!(
                    apply(undo, Layout::Ru),
                    (
                        if undo == Trigger::Reject {
                            Change::Reject
                        } else {
                            Change::Undo
                        },
                        Some(Layout::En)
                    )
                );
                assert_eq!(edit.read(uia, Trigger::Convert).unwrap().before, input);
                edit.select("🌳 ".encode_utf16().count(), end - 1);
                assert_eq!(
                    apply(Trigger::Convert, Layout::En),
                    (Change::Manual, Some(Layout::Ru))
                );
                edit.select(0, usize::MAX);
                assert_eq!(
                    edit.read(uia, Trigger::Convert).unwrap().selection,
                    corrected.before
                );
                assert_eq!(runtime.status().counts.manual, 2);
                assert_eq!(
                    runtime.settings().0.words.len(),
                    usize::from(undo == Trigger::Reject)
                );
            }
        }
    });
}

#[test]
fn two_manual_word_edits_teach_the_next_native_editor() {
    use crate::{
        config::Settings,
        engine::{Rules, manual},
        platform::{Change, Layout, Runtime, Snapshot},
    };
    with_automation(|uia| {
        let runtime = Runtime::new(
            Settings {
                enabled: true,
                ..Default::default()
            },
            Rules::bundled(),
            || {},
        );
        let mut identity = Identity::default();
        for (i, (text, trigger)) in [
            ("florp! ", Trigger::DoubleShift),
            ("florp", Trigger::DoubleShift),
            ("Florp ", Trigger::Boundary),
        ]
        .into_iter()
        .enumerate()
        {
            let edit = HiddenEdit::create(text, 0, i == 1);
            let end = text.encode_utf16().count();
            edit.select(if i == 1 { 0 } else { end }, end);
            let range = edit.read(uia, trigger).unwrap();
            let action = runtime.plan(Snapshot {
                app: "test.exe",
                layout: Layout::En,
                trigger,
                focus: identity.identify(uia, &range),
                before: &range.before,
                selection: &range.selection,
            });
            assert_eq!(
                action.change,
                if i == 2 { Change::Auto } else { Change::Manual }
            );
            assert!(range.commit(edit.hwnd, &action, || true, || true));
            runtime.applied(&action);
            edit.select(0, usize::MAX);
            assert_eq!(
                edit.read(uia, Trigger::Convert).unwrap().selection,
                manual(text, Layout::Ru, Layout::En)
            );
            assert_eq!(runtime.settings().0.replacements.len(), usize::from(i > 0));
        }
    });
}

#[test]
fn double_shift_in_native_edit_uses_one_gesture_and_keeps_both_quotes() {
    use crate::{
        config::Settings,
        engine::Rules,
        platform::{Change, Layout, Runtime, Snapshot},
    };
    with_automation(|uia| {
        let rules = Rules::bundled();
        for rich in [false, true] {
            let runtime = Runtime::new(
                Settings {
                    enabled: true,
                    ..Default::default()
                },
                rules.clone(),
                || {},
            );
            let edit = HiddenEdit::create("💬 @@", 0, rich);
            let mut identity = Identity::default();
            let mut double_shift = |layout| {
                let range = edit.read(uia, Trigger::DoubleShift).unwrap();
                let mut s = Snapshot {
                    app: "test.exe",
                    layout,
                    trigger: Trigger::Switch,
                    focus: identity.identify(uia, &range),
                    before: &range.before,
                    selection: &range.selection,
                };
                let first = runtime.plan(s);
                runtime.applied(&first);
                s.layout = first.layout.unwrap();
                s.trigger = Trigger::DoubleShift;
                let action = runtime.plan(s);
                assert_eq!(action.change, Change::Manual);
                assert!(range.commit(edit.hwnd, &action, || true, || true));
                runtime.applied(&action);
            };
            let end = "💬 @@".encode_utf16().count();
            edit.select(end, end);
            double_shift(Layout::En);
            edit.select(0, usize::MAX);
            assert_eq!(
                edit.read(uia, Trigger::Convert).unwrap().selection,
                "💬 \"\""
            );
            edit.select(end - 1, end - 1);
            assert!(replace_native(edit.hwnd, "ghbdtn"));
            double_shift(Layout::En);
            let caret = edit.read(uia, Trigger::DoubleShift).unwrap();
            assert_eq!(caret.before, "💬 \"привет");
            edit.select(0, usize::MAX);
            assert_eq!(
                edit.read(uia, Trigger::Convert).unwrap().selection,
                "💬 \"привет\""
            );
        }
    });
}
