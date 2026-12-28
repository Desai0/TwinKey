pub use crate::runtime::Runtime;
#[cfg(any(target_os = "macos", test))]
mod mac_edit;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::start;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::{request_access, start};

/// Ru is the ЙЦУКЕН PC variant (also available on macOS).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Layout {
    En,
    Ru,
    RuMac,
    #[default]
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    Input,
    Boundary,
    Erase,
    Reject,
    Switch,
    Convert,
    DoubleShift,
    Toggle,
}

impl Trigger {
    pub(crate) fn converts(self) -> bool {
        matches!(self, Self::Convert | Self::DoubleShift)
    }
}

#[derive(Clone, Copy)]
pub struct Snapshot<'a> {
    pub app: &'a str,
    pub focus: u64,
    pub layout: Layout,
    pub trigger: Trigger,
    pub before: &'a str,
    pub selection: &'a str,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Change {
    #[default]
    None,
    Switch,
    Auto,
    Manual,
    Typo,
    Undo,
    Reject,
}

/// A replacement is committed only after the adapter confirms the edit.
/// Lengths here are Unicode scalar values, not bytes or UTF-16 offsets.
#[derive(Default)]
pub struct Action {
    pub delete: usize,
    pub insert: String,
    pub layout: Option<Layout>,
    pub change: Change,
    pub(crate) original: String,
    pub(crate) focus: u64,
    pub(crate) previous: Layout,
    pub(crate) anchor: Option<u64>,
    pub(crate) manual_rule: Option<(String, String)>,
}
impl Action {
    pub fn is_empty(&self) -> bool {
        self.delete == 0 && self.layout.is_none()
    }
}

// An unmodified Esc belongs to TwinKey only immediately after a confirmed
// edit in this target. Any intervening input or navigation expires the ticket.
pub(super) struct EscapeGate<T>(std::sync::Mutex<Option<(T, u64, std::time::Instant)>>);
impl<T: PartialEq> EscapeGate<T> {
    pub const fn new() -> Self {
        Self(std::sync::Mutex::new(None))
    }
    pub fn arm(&self, target: T, revision: u64) {
        if let Ok(mut slot) = self.0.lock() {
            *slot = Some((target, revision, std::time::Instant::now()));
        }
    }
    pub fn take(&self, target: &T, revision: u64) -> bool {
        self.0
            .try_lock()
            .ok()
            .and_then(|mut slot| slot.take())
            .is_some_and(|(t, r, at)| {
                t == *target
                    && r.wrapping_add(1) == revision
                    && at.elapsed() < std::time::Duration::from_secs(30)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn escape_only_claims_the_next_event_in_the_same_editor_once() {
        let gate = EscapeGate::new();
        assert!(!gate.take(&2, 1));
        gate.arm(2, 1);
        assert!(!gate.take(&1, 2));
        gate.arm(2, 3);
        assert!(!gate.take(&2, 5));
        gate.arm(2, 5);
        assert!(gate.take(&2, 6));
        assert!(!gate.take(&2, 6));
    }
}
