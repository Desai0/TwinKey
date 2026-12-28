//! Only a pending correction can claim Esc. No character reconstruction,
//! COM, process opens, disk I/O, or waiting on the worker.
use super::{Notice, Runtime, Target, Trigger};
use ::windows::Win32::{
    Foundation::{LPARAM, LRESULT, WAIT_FAILED, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
use std::cell::RefCell;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    mpsc::SyncSender,
};
use std::time::Instant;

pub(super) static ESC: crate::platform::EscapeGate<Target> = crate::platform::EscapeGate::new();
static REVISION: AtomicU64 = AtomicU64::new(0);

// Other input can reach the low-level callback between two events of
// SendInput. Keep overlapping printable strokes in memory only for this
// synchronous replacement, never across focus changes or between edits.
struct EditFlight {
    target: Target,
    following: Vec<INPUT>,
}
static EDIT: std::sync::Mutex<Option<EditFlight>> = std::sync::Mutex::new(None);

pub(super) fn send_edit(input: &[INPUT], valid: impl Fn() -> bool) -> bool {
    let Some(target) = Target::current() else {
        return false;
    };
    {
        let Ok(mut flight) = EDIT.lock() else {
            return false;
        };
        if !valid() || flight.is_some() {
            return false;
        }
        *flight = Some(EditFlight {
            target,
            following: Vec::with_capacity(4),
        });
    }
    let ok = unsafe { SendInput(input, size_of::<INPUT>() as i32) as usize == input.len() };
    let Some(edit) = EDIT.lock().ok().and_then(|mut slot| slot.take()) else {
        return false;
    };
    if !edit.following.is_empty() && Target::current() == Some(edit.target) {
        unsafe {
            SendInput(&edit.following, size_of::<INPUT>() as i32);
        }
    }
    ok
}

fn follows_edit(key: &KBDLLHOOKSTRUCT) -> bool {
    let vk = VIRTUAL_KEY(key.vkCode as u16);
    if !matches!(
        category(vk),
        Some(Trigger::Input | Trigger::Boundary | Trigger::Erase)
    ) {
        return false;
    }
    let Ok(mut slot) = EDIT.try_lock() else {
        return false;
    };
    let Some(edit) = slot.as_mut() else {
        return false;
    };
    if Target::current() != Some(edit.target) || modified() || edit.following.len() >= 16 {
        return false;
    }
    // Let physical releases through. Always send a balanced tap even
    // when the release raced the end of SendInput.
    if key.flags.contains(LLKHF_UP) {
        return false;
    }
    let mut flags = KEYBD_EVENT_FLAGS::default();
    if key.flags.contains(LLKHF_EXTENDED) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    for dw_flags in [flags, flags | KEYEVENTF_KEYUP] {
        edit.following.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: key.scanCode as u16,
                    dwFlags: dw_flags,
                    ..Default::default()
                },
            },
        });
    }
    true
}
thread_local! {
    static LISTENER: RefCell<Option<Listener>> = const { RefCell::new(None) };
}

pub(super) fn revision() -> u64 {
    REVISION.load(Ordering::Acquire)
}

pub(super) fn modified() -> bool {
    [VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN]
        .iter()
        .any(|k| unsafe { GetAsyncKeyState(k.0 as i32) < 0 })
}

struct Listener {
    sender: SyncSender<Notice>,
    runtime: Runtime,
    shifts: Shifts,
}

#[derive(Default)]
struct Shifts {
    held: u8,
    both: bool,
    down: Option<(u32, Target)>,
    last_tap: Option<(u32, Target)>,
}

impl Shifts {
    fn cancel(&mut self) {
        self.down = None;
        self.last_tap = None;
    }

    fn shift(&mut self, bit: u8, up: bool, ms: u32, target: Option<Target>) -> Option<Trigger> {
        if !up {
            if self.held == 0 {
                self.down = target.map(|t| (ms, t));
                self.both = false;
            }
            self.held |= bit;
            self.both |= self.held == 3;
            return None;
        }
        if self.held & bit == 0 {
            return None;
        }
        self.held &= !bit;
        if self.held != 0 {
            return None;
        }
        let (start, original) = self.down.take()?;
        let tap = self.last_tap.take();
        if target != Some(original) || ms.wrapping_sub(start) > 400 {
            return None;
        }
        if self.both {
            return Some(Trigger::Toggle);
        }
        if tap.is_some_and(|(prev, t)| t == original && ms.wrapping_sub(prev) <= 360) {
            return Some(Trigger::DoubleShift);
        }
        // Immediate single tap avoids typing the next word in the old layout.
        // On double tap the core infers the target layout from the new word.
        self.last_tap = Some((ms, original));
        Some(Trigger::Switch)
    }
}

fn category(key: VIRTUAL_KEY) -> Option<Trigger> {
    match key {
        VK_PAUSE => Some(Trigger::Convert),
        VK_BACK => Some(Trigger::Erase),
        VK_SPACE => Some(Trigger::Boundary),
        // Printable families, without translating a key into a letter.
        VIRTUAL_KEY(0x30..=0x39 | 0x41..=0x5a | 0x60..=0x6f | 0xba..=0xc0 | 0xdb..=0xde | 0xe2) => {
            Some(Trigger::Input)
        }
        _ => None,
    }
}

impl Listener {
    fn keyboard(&mut self, event: &KBDLLHOOKSTRUCT) -> bool {
        let key = VIRTUAL_KEY(event.vkCode as u16);
        let up = event.flags.contains(LLKHF_UP);
        let shift = matches!(key, VK_LSHIFT | VK_RSHIFT | VK_SHIFT);
        if up && !shift {
            return false;
        }
        if !up {
            REVISION.fetch_add(1, Ordering::Release);
        }
        let trigger = if shift {
            let target = if modified() { None } else { Target::current() };
            self.shifts
                .shift(if key == VK_RSHIFT { 2 } else { 1 }, up, event.time, target)
        } else {
            self.shifts.cancel();
            if modified()
                || event.flags.contains(LLKHF_ALTDOWN)
                || (key == VK_PAUSE && self.shifts.held != 0)
            {
                return false;
            }
            if key == VK_ESCAPE && self.shifts.held == 0 {
                Some(Trigger::Reject)
            } else {
                category(key)
            }
        };
        if let Some(trigger) = trigger
            && let Some(target) = Target::current()
        {
            if trigger == Trigger::Reject && !ESC.take(&target, revision()) {
                return false;
            }
            return self
                .sender
                .try_send(Notice {
                    trigger,
                    target,
                    at: Instant::now(),
                    revision: revision(),
                })
                .is_ok()
                && trigger == Trigger::Reject;
        }
        false
    }
}

fn with_listener(f: impl FnOnce(&mut Listener)) {
    LISTENER.with(|state| {
        if let Ok(mut state) = state.try_borrow_mut()
            && let Some(listener) = state.as_mut()
            && listener.runtime.enabled()
        {
            f(listener);
        }
    });
}

unsafe extern "system" fn keyboard(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for HC_ACTION Windows supplies a live KBDLLHOOKSTRUCT.
        let key = unsafe { &*(l.0 as *const KBDLLHOOKSTRUCT) };
        if !key.flags.contains(LLKHF_INJECTED) {
            let mut used = false;
            with_listener(|listener| used = listener.keyboard(key));
            if used || follows_edit(key) {
                return LRESULT(1);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}

unsafe extern "system" fn mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    // Shift-click is selection, not a layout switch. Coordinates aren't used.
    if code == HC_ACTION as i32
        && matches!(
            w.0 as u32,
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN | WM_MOUSEWHEEL
        )
    {
        REVISION.fetch_add(1, Ordering::Release);
        with_listener(|listener| listener.shifts.cancel());
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}

struct Hook(HHOOK);
impl Drop for Hook {
    fn drop(&mut self) {
        unsafe {
            let _ = UnhookWindowsHookEx(self.0);
        }
    }
}

pub(super) fn listen(sender: SyncSender<Notice>, runtime: &Runtime) -> ::windows::core::Result<()> {
    LISTENER.with(|state| {
        state.replace(Some(Listener {
            sender,
            runtime: runtime.clone(),
            shifts: Shifts::default(),
        }));
    });
    // Install hooks only while the user has enabled the service. The atomic
    // guard above stops callbacks immediately while this loop disconnects.
    unsafe {
        let module = Some(GetModuleHandleW(None)?.into());
        loop {
            while !runtime.enabled() {
                std::thread::sleep(std::time::Duration::from_millis(180));
            }
            with_listener(|listener| listener.shifts = Shifts::default());
            let _keyboard = Hook(SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(keyboard),
                module,
                0,
            )?);
            let _mouse = Hook(SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), module, 0)?);
            runtime.ready();
            let mut msg = MSG::default();
            while runtime.enabled() {
                if MsgWaitForMultipleObjectsEx(None, 180, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
                    == WAIT_FAILED
                {
                    return Err(::windows::core::Error::from_thread());
                }
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_QUIT {
                        return Ok(());
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            REVISION.fetch_add(1, Ordering::Release);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const TARGET: Target = Target {
        window: 4,
        focus: 6,
        process: 10,
        thread: 1,
    };

    #[test]
    fn shift_chords_and_modifying_other_input_do_not_emit_extra_switches() {
        let mut shifts = Shifts::default();
        let here = Some(TARGET);
        assert_eq!(shifts.shift(1, false, 1, here), None);
        assert_eq!(shifts.shift(2, false, 30, here), None);
        assert_eq!(shifts.shift(2, true, 60, here), None);
        assert_eq!(shifts.shift(1, true, 90, here), Some(Trigger::Toggle));
        shifts.shift(1, false, 100, here);
        shifts.cancel();
        assert_eq!(shifts.shift(1, true, 180, here), None);
        shifts.shift(1, false, 200, here);
        assert_eq!(
            shifts.shift(1, true, 250, Some(Target { focus: 8, ..TARGET })),
            None
        );
        shifts.shift(1, false, 300, here);
        assert_eq!(shifts.shift(1, true, 1100, here), None);
    }

    #[test]
    fn double_tap_handles_autorepeat_timer_wrap_and_intervening_keys() {
        let mut shifts = Shifts::default();
        let here = Some(TARGET);
        let tap = |s: &mut Shifts, start: u32| {
            s.shift(1, false, start, here);
            s.shift(1, false, start + 5, here);
            s.shift(1, true, start + 20, here)
        };
        assert_eq!(tap(&mut shifts, u32::MAX - 60), Some(Trigger::Switch));
        assert_eq!(tap(&mut shifts, 80), Some(Trigger::DoubleShift));
        assert_eq!(tap(&mut shifts, 130), Some(Trigger::Switch));
        shifts.cancel();
        assert_eq!(tap(&mut shifts, 200), Some(Trigger::Switch));
        assert_eq!(tap(&mut shifts, 720), Some(Trigger::Switch));
    }
}
