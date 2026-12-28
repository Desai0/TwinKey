//! AppKit owns the Quartz event source and all input source operations.
//! The worker performs the slower cross-process Accessibility calls.
mod ax;
mod gestures;
mod source;

use super::{Action, Layout, Runtime, Snapshot, Trigger};
use dispatch2::run_on_main;
use objc2::MainThreadMarker;
use objc2_app_kit::NSWorkspace;
use objc2_application_services::{
    AXIsProcessTrusted, AXIsProcessTrustedWithOptions, AXUIElement, kAXTrustedCheckOptionPrompt,
};
use objc2_core_foundation::{CFDictionary, kCFBooleanTrue};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

const ACCESS: &str = "Разрешите TwinKey управлять компьютером в разделе «Конфиденциальность и безопасность» → «Универсальный доступ».";
const INPUT: &str =
    "Проверьте разрешение TwinKey в разделе «Мониторинг ввода» и перезапустите приложение.";
const LAYOUTS: &str =
    "Добавьте источники ввода ABC или США и «Русская» или «Русская — ПК» в настройках клавиатуры.";

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGRequestListenEventAccess() -> bool;
}

/// Only an explicit user action can trigger a system permission prompt.
pub fn request_access() {
    unsafe {
        if AXIsProcessTrusted() {
            CGRequestListenEventAccess();
        } else if let Some(yes) = kCFBooleanTrue {
            let options = CFDictionary::from_slices(&[kAXTrustedCheckOptionPrompt], &[yes]);
            AXIsProcessTrustedWithOptions(Some(options.as_opaque()));
        }
    }
}

pub fn start(runtime: Runtime) -> Result<(), String> {
    thread::Builder::new()
        .name("twinkey-accessibility".into())
        .spawn(move || worker(runtime))
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[derive(PartialEq, Eq)]
struct Application {
    pid: i32,
    bundle: String,
}

fn frontmost(_: MainThreadMarker) -> Option<Application> {
    let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
    let pid = app.processIdentifier();
    if pid <= 0 || pid as u32 == std::process::id() {
        return None;
    }
    let mut bundle = app.bundleIdentifier()?.to_string();
    // Keep the bundle ID as the final path component for app overrides.
    // Only the two supported game folder names matter to the shared policy.
    if let Some(path) = app.bundleURL().and_then(|u| u.path()) {
        let path = path.to_string().to_lowercase();
        if path.contains("/games/") || path.contains("/steamapps/") {
            bundle.insert_str(0, "/games/");
        }
    }
    Some(Application { pid, bundle })
}

struct Notice {
    trigger: Trigger,
    revision: u64,
    app: Application,
    at: Instant,
}

impl Notice {
    fn shortcut(&self) -> bool {
        matches!(self.trigger, Trigger::Switch | Trigger::Toggle)
    }

    fn current(&self, runtime: &Runtime) -> bool {
        runtime.enabled()
            && self.at.elapsed() < Duration::from_millis(450)
            && (self.shortcut() || self.revision == gestures::revision())
            && !source::secure_input()
    }

    fn active(&self, main: MainThreadMarker, runtime: &Runtime) -> bool {
        self.current(runtime) && frontmost(main).as_ref() == Some(&self.app)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Paused,
    NeedsAccess,
    NeedsInput,
    NeedsLayouts,
    Running,
}

fn configure(runtime: &Runtime, sender: &SyncSender<Notice>, enabled: bool) -> State {
    let trusted = enabled && unsafe { AXIsProcessTrusted() };
    let attached = run_on_main(|main| gestures::configure(main, trusted, runtime, sender));
    if !enabled {
        return State::Paused;
    }
    if !trusted {
        return State::NeedsAccess;
    }
    if !attached {
        return State::NeedsInput;
    }
    let pair = run_on_main(|main| source::Sources::enabled(main)?.pair());
    runtime.russian_layout(pair.unwrap_or_default());
    if pair.is_some() {
        State::Running
    } else {
        State::NeedsLayouts
    }
}

fn worker(runtime: Runtime) {
    let (sender, receiver) = sync_channel(16);
    let mut system = None;
    let mut next = Instant::now();
    let mut active = false;
    let mut previous = None;
    loop {
        if previous.is_none() || (active && Instant::now() >= next) || runtime.enabled() != active {
            active = runtime.enabled();
            let state = configure(&runtime, &sender, active);
            if !matches!(state, State::Running | State::NeedsLayouts) {
                system = None;
            } else if system.is_none() {
                // Do not open an AX client before explicit activation and trust.
                // Bound calls so a stalled client cannot block the next editor.
                let client = unsafe { AXUIElement::new_system_wide() };
                unsafe { client.set_messaging_timeout(0.08) };
                system = Some(client);
            }
            if previous != Some(state) {
                match state {
                    State::NeedsAccess => runtime.problem(ACCESS),
                    State::NeedsInput => runtime.problem(INPUT),
                    State::NeedsLayouts => runtime.problem(LAYOUTS),
                    State::Running | State::Paused => runtime.ready(),
                }
                previous = Some(state);
            }
            // Reinstall after a permissions change, release on pause, and pick
            // up input sources the user adds while TwinKey is already running.
            next = Instant::now() + Duration::from_secs(2);
        }
        if let Ok(event) = receiver.recv_timeout(Duration::from_millis(250))
            && let Some(client) = system.as_ref()
        {
            process(&runtime, client, event);
        }
    }
}

fn process(runtime: &Runtime, system: &AXUIElement, event: Notice) {
    let app = &event.app.bundle;
    let report = |stage| runtime.editor_status(stage);
    let mut stage = "Нет доступа к полю ввода";
    if !event.current(runtime) {
        return;
    }
    if !runtime.allowed(app, event.trigger) {
        if event.trigger == Trigger::Boundary {
            report("Автопереключение отключено или действует исключение");
        }
        return;
    }
    if !event.shortcut() {
        // The tap observes key-down before the foreground editor consumes it.
        thread::sleep(Duration::from_millis(16).saturating_sub(event.at.elapsed()));
    }
    let Some(layout) =
        run_on_main(|main| event.active(main, runtime).then(|| source::current(main)))
    else {
        return;
    };
    if layout == Layout::Other && event.trigger != Trigger::Toggle {
        report("Раскладка не поддерживается");
        return;
    }
    let mut snapshot = Snapshot {
        app,
        layout,
        trigger: event.trigger,
        focus: event.app.pid as u64,
        before: "",
        selection: "",
    };
    let editor = if event.shortcut() {
        None
    } else {
        let mut attempts = 0;
        loop {
            let Some(editor) = ax::Editor::capture(
                system,
                event.app.pid,
                event.trigger,
                || event.current(runtime),
                &mut stage,
            ) else {
                if event.current(runtime)
                    && (event.trigger == Trigger::Boundary || event.trigger.converts())
                {
                    report(stage);
                }
                return;
            };
            if event.trigger == Trigger::Boundary
                && !editor.parts().0.ends_with([' ', '\u{a0}'])
                && attempts < 3
                && event.current(runtime)
            {
                attempts += 1;
                thread::sleep(Duration::from_millis(12));
                continue;
            }
            break Some(editor);
        }
    };
    if let Some(editor) = &editor {
        snapshot.focus = editor.identity;
        (snapshot.before, snapshot.selection) = editor.parts();
        if event.trigger == Trigger::Boundary && !snapshot.before.ends_with([' ', '\u{a0}']) {
            report("Редактор ещё не показал пробел у курсора");
            return;
        }
        if event.trigger == Trigger::Input
            && snapshot
                .before
                .ends_with(['.', ',', ':', ';', '!', '?', '…', '»', '”'])
        {
            snapshot.trigger = Trigger::Boundary;
        }
    }
    if !event.current(runtime) {
        return;
    }
    let action = runtime.plan(snapshot);
    if action.is_empty() {
        if snapshot.trigger == Trigger::Boundary {
            if runtime.can_reject(snapshot) && event.current(runtime) {
                gestures::ESC.arm(event.app.pid, event.revision);
            }
            report("Поле доступно, замена не потребовалась");
        }
        return;
    }
    let change = action.layout.filter(|l| *l != layout);
    let valid = run_on_main(|main| {
        event.active(main, runtime)
            && source::current(main) == layout
            && (change.is_none()
                || source::Sources::enabled(main)
                    .and_then(|s| s.pair())
                    .is_some())
    });
    if !valid {
        return;
    }
    if action.delete > 0
        && !editor.is_some_and(|e| e.replace(&action, || event.current(runtime), &mut stage))
    {
        report(stage);
        return;
    }
    if action.delete > 0 {
        report("Исправление применено");
    }
    if let Some(next) = change {
        let switched = run_on_main(|main| {
            if !event.active(main, runtime) || source::current(main) != layout {
                return None;
            }
            Some(source::Sources::enabled(main).is_some_and(|s| s.select(next)))
        });
        match switched {
            Some(false) => runtime.problem(LAYOUTS),
            Some(true) if !runtime.status().ready => runtime.ready(),
            _ => {}
        }
        // A foreground change cancels a late layout request. A completed
        // text replacement remains undoable even in that case.
        if switched != Some(true) && action.delete == 0 {
            return;
        }
    }
    runtime.applied(&action);
    if matches!(action.change, super::Change::Auto | super::Change::Typo)
        && event.current(runtime)
        && runtime.allowed(app, Trigger::Reject)
    {
        gestures::ESC.arm(event.app.pid, event.revision);
    }
}
