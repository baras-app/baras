//! Where an overlay drew player names, so the streaming mirror can paint over them.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::class_icons::Role;

static RECORDING: AtomicBool = AtomicBool::new(false);

/// Turned on while the streaming mirror runs; off, overlays record nothing
pub fn set_recording(on: bool) {
    RECORDING.store(on, Ordering::Relaxed);
}

pub(crate) fn is_recording() -> bool {
    RECORDING.load(Ordering::Relaxed)
}

/// Who a covered name stands for: the role and its 1-based place in the list
#[derive(Debug, Clone, Copy)]
pub struct NameAlias {
    pub role: Option<Role>,
    pub index: u8,
    /// The local player, whose name a streamer may want to keep
    pub is_self: bool,
}

impl NameAlias {
    pub(crate) fn label(&self) -> String {
        let role = match self.role {
            Some(Role::Tank) => "Tank",
            Some(Role::Healer) => "Healer",
            Some(Role::Damage) => "DPS",
            None => "Player",
        };
        format!("{role} {}", self.index)
    }
}

/// One drawn name: the same patch of the window with the alias drawn in the
/// name's place, in the overlay's own font and text style
#[derive(Debug, Clone)]
pub struct NameCover {
    /// (x, y, width, height) in window pixels
    pub rect: (u32, u32, u32, u32),
    /// Premultiplied RGBA
    pub pixels: Vec<u8>,
    pub is_self: bool,
}
