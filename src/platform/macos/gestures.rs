//! The Quartz callback classifies gestures only. No raw key codes or typed
//! characters leave it, and all editor communication runs on the AX worker.
use super::{Notice, Runtime, Trigger, frontmost, source};
use objc2::MainThreadMarker;
use objc2_core_foundation::{
    CFMachPort, CFRetained, CFRunLoop, CFRunLoopSource, kCFRunLoopCommonModes,
};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventFlags as Flags, CGEventTapLocation, CGEventTapOptions,
    CGEventTapPlacement, CGEventTapProxy, CGEventType as Kind,
};
use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::{self, NonNull};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    mpsc::SyncSender,
};
use std::time::Instant;

pub(super) const OWN_EDIT: i64 = 0x5457_494e_4544_4954;
pub(super) static ESC: crate::platform::EscapeGate<i32> = crate::platform::EscapeGate::new();
static REVISION: AtomicU64 = AtomicU64::new(0);
thread_local! {
    static LISTENER: RefCell<Option<Listener>> = const { RefCell::new(None) };
}

pub(super) fn revision() -> u64 {
    REVISION.load(Ordering::Acquire)
}

#[derive(Default)]
struct Shifts {
    held: u8,
    press: Option<(u64, i32)>,
    previous: Option<(u64, i32)>,
    chord: bool,
}

impl Shifts {
    fn cancel(&mut self) {
        self.press = None;
        self.previous = None;
    }

    fn changed(&mut self, bit: u8, mask: u64, now: u64, pid: i32) -> Option<Trigger> {
        // NX_DEVICELSHIFTKEYMASK / NX_DEVICERSHIFTKEYMASK, falling back
        // to aggregate Shift plus the changed side on virtual keyboards.
        let sides = ((mask >> 1) & 3) as u8;
        let held = if mask & Flags::MaskShift.bits() == 0 {
            0
        } else if sides != 0 {
            sides
        } else {
            self.held ^ bit
        };
        let previous = std::mem::replace(&mut self.held, held);
        if previous == 0 && held == bit {
            self.press = Some((now, pid));
            self.chord = false;
        }
        self.chord |= held == 3;
        if held != 0 || previous & bit == 0 {
            return None;
        }
        let (start, original) = self.press.take()?;
        let last = self.previous.take();
        if original != pid || now.checked_sub(start)? > 400 {
            return None;
        }
        if self.chord {
            return Some(Trigger::Toggle);
        }
        if let Some((at, app)) = last
            && app == pid
            && now.checked_sub(at)? <= 360
        {
            return Some(Trigger::DoubleShift);
        }
        self.previous = Some((now, pid));
        Some(Trigger::Switch)
    }
}

struct Listener {
    port: CFRetained<CFMachPort>,
    source: CFRetained<CFRunLoopSource>,
    runtime: Runtime,
    sender: SyncSender<Notice>,
    shifts: Shifts,
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.source.invalidate();
        self.port.invalidate();
        REVISION.fetch_add(1, Ordering::Release);
    }
}

impl Listener {
    fn observe(&mut self, kind: Kind, event: &CGEvent, main: MainThreadMarker) -> bool {
        if kind == Kind::KeyDown
            && CGEvent::integer_value_field(Some(event), CGEventField::EventSourceUserData)
                == OWN_EDIT
        {
            return false;
        }
        if kind != Kind::FlagsChanged {
            REVISION.fetch_add(1, Ordering::Release);
            self.shifts.cancel();
        }
        if !matches!(kind, Kind::KeyDown | Kind::FlagsChanged)
            || !self.runtime.enabled()
            || source::secure_input()
        {
            self.shifts.cancel();
            return false;
        }
        let Some(app) = frontmost(main) else {
            self.shifts.cancel();
            return false;
        };
        let target =
            CGEvent::integer_value_field(Some(event), CGEventField::EventTargetUnixProcessID);
        if target > 0 && target != i64::from(app.pid) {
            self.shifts.cancel();
            return false;
        }
        let code = CGEvent::integer_value_field(Some(event), CGEventField::KeyboardEventKeycode);
        let flags = CGEvent::flags(Some(event));
        let mods = flags & (Flags::MaskCommand | Flags::MaskAlternate | Flags::MaskControl);
        if !mods.is_empty() {
            self.shifts.cancel();
            REVISION.fetch_add(1, Ordering::Release);
            // Opt-in native Paste and Match Style. We never access the clipboard.
            if kind == Kind::KeyDown
                && code == 9
                && mods == Flags::MaskCommand
                && !flags.intersects(Flags::MaskShift | Flags::MaskSecondaryFn)
                && self.runtime.plain_paste(&app.bundle)
            {
                CGEvent::set_flags(Some(event), flags | Flags::MaskAlternate | Flags::MaskShift);
            }
            return false;
        }
        let trigger = if kind == Kind::FlagsChanged {
            let bit = match code {
                56 => 1,
                60 => 2,
                _ => {
                    self.shifts.cancel();
                    return false;
                }
            };
            let ms = CGEvent::timestamp(Some(event)) / 1_000_000;
            self.shifts.changed(bit, flags.bits(), ms, app.pid)
        } else {
            match code {
                113 if !flags.contains(Flags::MaskShift)
                    && CGEvent::integer_value_field(
                        Some(event),
                        CGEventField::KeyboardEventAutorepeat,
                    ) == 0 =>
                {
                    Some(Trigger::Convert)
                } // F15 (Pause on extended keyboards)
                _ if flags.contains(Flags::MaskSecondaryFn) => None,
                53 if !flags.contains(Flags::MaskShift)
                    && CGEvent::integer_value_field(
                        Some(event),
                        CGEventField::KeyboardEventAutorepeat,
                    ) == 0
                    && ESC.take(&app.pid, revision()) =>
                {
                    Some(Trigger::Reject)
                }
                49 => Some(Trigger::Boundary),
                51 => Some(Trigger::Erase),
                0..=35 | 37..=47 | 50 | 65 | 67 | 69 | 75 | 78 | 81..=89 | 91 | 92 => {
                    Some(Trigger::Input)
                }
                _ => None,
            }
        };
        if let Some(trigger) = trigger {
            if kind == Kind::FlagsChanged {
                REVISION.fetch_add(1, Ordering::Release);
            }
            return self
                .sender
                .try_send(Notice {
                    app,
                    trigger,
                    at: Instant::now(),
                    revision: revision(),
                })
                .is_ok()
                && trigger == Trigger::Reject;
        }
        false
    }
}

unsafe extern "C-unwind" fn callback(
    _: CGEventTapProxy,
    kind: Kind,
    event: NonNull<CGEvent>,
    _: *mut c_void,
) -> *mut CGEvent {
    let mut used = false;
    LISTENER.with(|slot| {
        let Ok(mut slot) = slot.try_borrow_mut() else {
            return;
        };
        let Some(listener) = slot.as_mut() else {
            return;
        };
        if matches!(
            kind,
            Kind::TapDisabledByTimeout | Kind::TapDisabledByUserInput
        ) {
            listener.shifts = Shifts::default();
            REVISION.fetch_add(1, Ordering::Release);
            CGEvent::tap_enable(&listener.port, true);
        } else if let Some(main) = MainThreadMarker::new() {
            // Quartz owns the event for the duration of this callback.
            used = listener.observe(kind, unsafe { event.as_ref() }, main);
        }
    });
    if used {
        ptr::null_mut()
    } else {
        event.as_ptr()
    }
}

pub(super) fn configure(
    _: MainThreadMarker,
    enabled: bool,
    runtime: &Runtime,
    sender: &SyncSender<Notice>,
) -> bool {
    LISTENER.with(|slot| {
        let mut slot = slot.borrow_mut();
        if !enabled {
            slot.take();
            return true;
        }
        if let Some(listener) = slot.as_ref()
            && listener.port.is_valid()
        {
            if !CGEvent::tap_is_enabled(&listener.port) {
                CGEvent::tap_enable(&listener.port, true);
            }
            return CGEvent::tap_is_enabled(&listener.port);
        }
        let mask = [
            Kind::KeyDown,
            Kind::FlagsChanged,
            Kind::LeftMouseDown,
            Kind::RightMouseDown,
            Kind::OtherMouseDown,
            Kind::ScrollWheel,
        ]
        .into_iter()
        .fold(0u64, |bits, kind| bits | (1 << kind.0));
        // No callback pointer to application data escapes its lifetime.
        // Esc can be consumed for a pending correction. Paste formatting is opt-in.
        let Some(port) = (unsafe {
            CGEvent::tap_create(
                CGEventTapLocation::AnnotatedSessionEventTap,
                CGEventTapPlacement::TailAppendEventTap,
                CGEventTapOptions::Default,
                mask,
                Some(callback),
                ptr::null_mut(),
            )
        }) else {
            return false;
        };
        let Some(source) = CFMachPort::new_run_loop_source(None, Some(&port), 0) else {
            return false;
        };
        let Some(main) = CFRunLoop::main() else {
            return false;
        };
        main.add_source(Some(&source), unsafe { kCFRunLoopCommonModes });
        CGEvent::tap_enable(&port, true);
        *slot = Some(Listener {
            port,
            source,
            runtime: runtime.clone(),
            sender: sender.clone(),
            shifts: Shifts::default(),
        });
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const DOWN: u64 = 1 << 17;

    #[test]
    fn double_shift_switches_once_then_converts() {
        let mut s = Shifts::default();
        assert_eq!(s.changed(1, DOWN | 2, 1, 5), None);
        assert_eq!(s.changed(1, 0, 40, 5), Some(Trigger::Switch));
        s.changed(2, DOWN | 4, 150, 5);
        assert_eq!(s.changed(2, 0, 180, 5), Some(Trigger::DoubleShift));
        s.changed(1, DOWN, 210, 5);
        assert_eq!(s.changed(1, 0, 250, 5), Some(Trigger::Switch));
    }

    #[test]
    fn chord_is_not_a_double_tap_and_modifying_input_does_nothing() {
        for sides in [false, true] {
            let mut s = Shifts::default();
            let mask = |bits| if sides { DOWN | bits } else { DOWN };
            s.changed(1, mask(2), 1, 7);
            s.changed(2, mask(6), 15, 7);
            assert_eq!(s.changed(1, mask(4), 35, 7), None);
            assert_eq!(s.changed(2, 0, 50, 7), Some(Trigger::Toggle));
            s.changed(1, mask(2), 60, 7);
            s.cancel();
            assert_eq!(s.changed(1, 0, 90, 7), None);
            s.changed(1, mask(2), 125, 7);
            assert_eq!(s.changed(1, 0, 180, 9), None);
            s.changed(1, mask(2), 260, 9);
            assert_eq!(s.changed(1, 0, 700, 9), None);
        }
    }
}
