//! Windows input service. The callback never decodes a key into text. Only a
//! coarse gesture crosses to the MTA thread, which asks the focused editor for
//! an eligible range and validates it again immediately before editing.
mod editor;
mod gestures;

use super::{Layout, Runtime, Snapshot, Trigger};
use ::windows::Win32::{
    Foundation::{CloseHandle, HWND, LPARAM, WPARAM},
    System::{
        Com::{
            CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
            CoUninitialize,
        },
        Threading::{
            OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
    },
    UI::{
        Accessibility::{CUIAutomation8, IUIAutomation2},
        Input::KeyboardAndMouse::{GetKeyboardLayout, GetKeyboardLayoutList, HKL},
        WindowsAndMessaging::{
            GUITHREADINFO, GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId,
            PostMessageW, WM_INPUTLANGCHANGEREQUEST,
        },
    },
};
use ::windows::core::PWSTR;
use std::{
    sync::mpsc::{Receiver, sync_channel},
    thread,
    time::{Duration, Instant},
};

pub fn start(runtime: Runtime) -> Result<(), String> {
    thread::Builder::new()
        .name("twinkey-automation".into())
        .spawn(move || {
            // SAFETY: this dedicated, windowless thread owns all UIA objects.
            unsafe {
                if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
                    runtime.problem("Не удалось запустить COM для работы с текстом.");
                    return;
                }
                if let Ok(automation) = CoCreateInstance::<_, IUIAutomation2>(
                    &CUIAutomation8,
                    None,
                    CLSCTX_INPROC_SERVER,
                ) {
                    let _ = automation.SetAutoSetFocus(false);
                    let _ = automation.SetConnectionTimeout(300);
                    let _ = automation.SetTransactionTimeout(180);
                    if let Err(e) = run(&automation, &runtime) {
                        runtime.problem(&format!("Не удалось запустить сочетания клавиш ({e})."));
                    }
                } else {
                    runtime.problem("Не удалось запустить службу UI Automation.");
                }
                CoUninitialize();
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn run(automation: &IUIAutomation2, runtime: &Runtime) -> std::io::Result<()> {
    let (sender, receiver) = sync_channel(16);
    let status = runtime.clone();
    thread::Builder::new()
        .name("twinkey-shortcuts".into())
        .spawn(move || {
            if let Err(e) = gestures::listen(sender, &status) {
                status.problem(&format!("Не удалось подключить сочетания клавиш ({e})."));
            }
        })?;
    work(automation, receiver, runtime);
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Target {
    window: usize,
    focus: usize,
    process: u32,
    thread: u32,
}

impl Target {
    fn current() -> Option<Self> {
        // Only handle identities are captured here. The callbacks never open
        // a process or call into another window procedure.
        unsafe {
            let window = GetForegroundWindow();
            if window.0.is_null() {
                return None;
            }
            let mut info = GUITHREADINFO {
                cbSize: size_of::<GUITHREADINFO>() as u32,
                ..Default::default()
            };
            GetGUIThreadInfo(0, &mut info).ok()?;
            if info.hwndActive != window {
                return None;
            }
            let focus = if info.hwndFocus.0.is_null() {
                window
            } else {
                info.hwndFocus
            };
            let mut process = 0;
            let thread = GetWindowThreadProcessId(focus, Some(&mut process));
            (thread != 0 && process != 0).then_some(Self {
                window: window.0 as usize,
                focus: focus.0 as usize,
                process,
                thread,
            })
        }
    }

    fn hwnd(self) -> HWND {
        HWND(self.focus as _)
    }

    fn app(self) -> Option<String> {
        unsafe {
            let process =
                OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, self.process).ok()?;
            let mut path = [0u16; 2048];
            let mut len = path.len() as u32;
            let result = QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_WIN32,
                PWSTR(path.as_mut_ptr()),
                &mut len,
            );
            let _ = CloseHandle(process);
            result.ok()?;
            String::from_utf16(path.get(..len as usize)?).ok()
        }
    }

    fn layout(self) -> Layout {
        language(unsafe { GetKeyboardLayout(self.thread) })
    }

    fn request(self, keyboard: HKL) -> bool {
        // Windows asks the foreground application to accept an installed HKL.
        // Never install a layout or change the user's persistent preferences.
        unsafe {
            PostMessageW(
                Some(self.hwnd()),
                WM_INPUTLANGCHANGEREQUEST,
                WPARAM(0),
                LPARAM(keyboard.0 as isize),
            )
            .is_ok()
        }
    }
}

fn language(keyboard: HKL) -> Layout {
    match keyboard.0 as u16 {
        0x0409 => Layout::En,
        0x0419 => Layout::Ru,
        _ => Layout::Other,
    }
}

fn installed(layout: Layout) -> Option<HKL> {
    let mut list = [HKL::default(); 64];
    let count = unsafe { GetKeyboardLayoutList(Some(&mut list)) };
    list.get(..count as usize)?
        .iter()
        .copied()
        .find(|h| language(*h) == layout)
}

struct Notice {
    target: Target,
    trigger: Trigger,
    at: Instant,
    revision: u64,
}

impl Notice {
    fn current(&self) -> bool {
        let shortcut = matches!(self.trigger, Trigger::Toggle | Trigger::Switch);
        self.at.elapsed() < Duration::from_millis(if shortcut { 350 } else { 500 })
            && (shortcut || self.revision == gestures::revision())
            && Target::current() == Some(self.target)
    }
}

fn work(automation: &IUIAutomation2, receiver: Receiver<Notice>, runtime: &Runtime) {
    let mut identity = editor::Identity::default();
    let mut missing_layout = false;
    while let Ok(event) = receiver.recv() {
        let target = event.target;
        let shortcut = matches!(event.trigger, Trigger::Toggle | Trigger::Switch);
        if !event.current() || !runtime.enabled() {
            continue;
        }
        let Some(app) = target.app() else { continue };
        if !runtime.allowed(&app, event.trigger) {
            continue;
        }
        let layout = target.layout();
        let range = if shortcut {
            None
        } else {
            if target.process == std::process::id() || layout == Layout::Other {
                continue;
            }
            // WH_KEYBOARD_LL runs *before* delivery. Let the editor consume
            // that input; abandon it if another edit or navigation raced us.
            let delay = Duration::from_millis(15).saturating_sub(event.at.elapsed());
            thread::sleep(delay);
            if !event.current() || gestures::modified() {
                continue;
            }
            let Some(range) = editor::Range::focused(automation, target, event.trigger) else {
                continue;
            };
            Some(range)
        };
        let mut snapshot = Snapshot {
            app: &app,
            focus: target.focus as u64,
            layout,
            trigger: event.trigger,
            before: "",
            selection: "",
        };
        if let Some(range) = &range {
            snapshot.focus = identity.identify(automation, range);
            snapshot.before = &range.before;
            snapshot.selection = &range.selection;
            if event.trigger == Trigger::Input
                && range
                    .before
                    .ends_with(['.', ',', ':', ';', '!', '?', '…', '»', '”'])
            {
                snapshot.trigger = Trigger::Boundary;
            }
            // Chromium represents a trailing typed space in contenteditable as NBSP.
            if event.trigger == Trigger::Boundary && !range.before.ends_with([' ', '\u{a0}']) {
                continue;
            }
        }
        let valid = || {
            runtime.enabled()
                && event.current()
                && target.layout() == layout
                && (shortcut || !gestures::modified())
        };
        if !valid() {
            continue;
        }
        let action = runtime.plan(snapshot);
        if action.is_empty() {
            if snapshot.trigger == Trigger::Boundary
                && runtime.can_reject(snapshot)
                && event.current()
            {
                gestures::ESC.arm(target, event.revision);
            }
            continue;
        }
        let new_layout = if let Some(next) = action.layout.filter(|l| *l != layout) {
            let Some(keyboard) = installed(next) else {
                if !missing_layout {
                    runtime.problem(
                        "Добавьте английскую (США) и русскую раскладки в параметрах Windows.",
                    );
                    missing_layout = true;
                }
                continue;
            };
            if missing_layout {
                runtime.ready();
                missing_layout = false;
            }
            Some(keyboard)
        } else {
            None
        };
        if action.delete > 0 {
            let Some(range) = range else { continue };
            if !range.replace(automation, target, &action, valid) {
                continue;
            }
        }
        if let Some(keyboard) = new_layout
            && (!valid() || !target.request(keyboard))
            && action.delete == 0
        {
            continue;
        }
        runtime.applied(&action);
        if matches!(action.change, super::Change::Auto | super::Change::Typo)
            && event.current()
            && runtime.allowed(&app, Trigger::Reject)
        {
            gestures::ESC.arm(target, event.revision);
        }
    }
}
