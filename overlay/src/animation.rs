//! Global on/off for one-shot overlay animations (cooldown ready pulse, timer
//! emphasis flash) and the icon countdown wipe, set from `OverlaySettings` on
//! every config save

use std::sync::atomic::{AtomicBool, Ordering};

static ENABLED: AtomicBool = AtomicBool::new(false);

pub fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::Relaxed);
}

pub(crate) fn is_enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

static ICON_WIPE: AtomicBool = AtomicBool::new(true);

pub fn set_icon_wipe(enabled: bool) {
    ICON_WIPE.store(enabled, Ordering::Relaxed);
}

pub(crate) fn is_icon_wipe_enabled() -> bool {
    ICON_WIPE.load(Ordering::Relaxed)
}
