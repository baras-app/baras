//! Global on/off for one-shot overlay animations (cooldown ready pulse, timer
//! emphasis flash), set from `OverlaySettings::animations` on every config save

use std::sync::atomic::{AtomicBool, Ordering};

static ENABLED: AtomicBool = AtomicBool::new(false);

pub fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::Relaxed);
}

pub fn is_enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}
