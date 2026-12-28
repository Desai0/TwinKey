//! Text Input Source Services must run on the AppKit thread.
use super::Layout;
use objc2::MainThreadMarker;
use objc2_core_foundation::{CFArray, CFDictionary, CFRetained, CFString, CFType};
use std::ptr::NonNull;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    static kTISPropertyInputSourceID: &'static CFString;
    fn TISCopyCurrentKeyboardInputSource() -> Option<NonNull<CFType>>;
    fn TISCreateInputSourceList(
        properties: Option<&CFDictionary>,
        include_disabled: u8,
    ) -> Option<NonNull<CFArray>>;
    fn TISGetInputSourceProperty(source: &CFType, name: &CFString) -> *const CFType;
    fn TISSelectInputSource(source: &CFType) -> i32;
    fn IsSecureEventInputEnabled() -> u8;
}

pub(super) fn secure_input() -> bool {
    unsafe { IsSecureEventInputEnabled() != 0 }
}

fn identify(source: &CFType) -> Layout {
    // The returned ID is borrowed from the input source.
    let id = unsafe { TISGetInputSourceProperty(source, kTISPropertyInputSourceID).as_ref() };
    match id
        .and_then(CFType::downcast_ref::<CFString>)
        .map(ToString::to_string)
        .as_deref()
    {
        Some("com.apple.keylayout.US" | "com.apple.keylayout.ABC") => Layout::En,
        Some("com.apple.keylayout.Russian") => Layout::RuMac,
        Some("com.apple.keylayout.RussianWin") => Layout::Ru,
        // Never reinterpret phonetic layouts or in-progress IME compositions.
        _ => Layout::Other,
    }
}

pub(super) fn current(_: MainThreadMarker) -> Layout {
    // TIS Copy/Create functions return owned CF objects.
    let source = unsafe { TISCopyCurrentKeyboardInputSource().map(|p| CFRetained::from_raw(p)) };
    source.as_deref().map_or(Layout::Other, identify)
}

pub(super) struct Sources(CFRetained<CFArray>);

impl Sources {
    pub(super) fn enabled(_: MainThreadMarker) -> Option<Self> {
        unsafe { TISCreateInputSourceList(None, 0).map(|p| Self(CFRetained::from_raw(p))) }
    }

    fn iter(&self) -> impl Iterator<Item = (Layout, &CFType)> {
        (0..self.0.count()).filter_map(|i| {
            // Index is in bounds. TIS only puts input sources in this immutable
            // array, which retains them for the duration of this borrow.
            let source = unsafe { self.0.value_at_index(i).cast::<CFType>().as_ref()? };
            Some((identify(source), source))
        })
    }

    pub(super) fn pair(&self) -> Option<Layout> {
        let (mut en, mut pc, mut mac) = (false, false, false);
        for (layout, _) in self.iter() {
            match layout {
                Layout::En => en = true,
                Layout::Ru => pc = true,
                Layout::RuMac => mac = true,
                Layout::Other => {}
            }
        }
        match (en, pc, mac) {
            (true, true, true) => Some(Layout::Other), // keep the user's preference
            (true, true, false) => Some(Layout::Ru),
            (true, false, true) => Some(Layout::RuMac),
            _ => None,
        }
    }

    pub(super) fn select(&self, desired: Layout) -> bool {
        if desired == Layout::Other {
            return false;
        }
        let mut fallback = None;
        for (layout, source) in self.iter() {
            if layout == desired {
                return unsafe { TISSelectInputSource(source) == 0 };
            }
            if matches!(
                (desired, layout),
                (Layout::Ru, Layout::RuMac) | (Layout::RuMac, Layout::Ru)
            ) {
                fallback = Some(source);
            }
        }
        fallback.is_some_and(|source| unsafe { TISSelectInputSource(source) == 0 })
    }
}
