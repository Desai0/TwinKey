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
    Switch,
    Convert,
    Toggle,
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
}
impl Action {
    pub fn is_empty(&self) -> bool {
        self.delete == 0 && self.layout.is_none()
    }
}
