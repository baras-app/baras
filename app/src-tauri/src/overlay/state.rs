use std::collections::HashMap;
use std::mem::{Discriminant, discriminant};
use std::thread::JoinHandle;

use baras_overlay::{OverlayConfigUpdate, OverlayData};

use baras_types::{MetricType, OverlayType};

use crate::mailbox::{Queued, Sender};

// ─────────────────────────────────────────────────────────────────────────────
// Commands and Events
// ─────────────────────────────────────────────────────────────────────────────

pub enum OverlayCommand {
    SetMoveMode(bool),
    SetRearrangeMode(bool),
    UpdateData(OverlayData),
    UpdateConfig(OverlayConfigUpdate),
    SetFontFamily(String),
    SetFrameStyle(baras_types::FrameStyle),
    /// Pin the render scale (`None` = follow the window size)
    SetScale(f32),
    SetBarGap(f32),
    /// Screen coordinates
    SetPosition(i32, i32),
    SetSize(u32, u32),
    GetPosition(tokio::sync::oneshot::Sender<PositionEvent>),
    CaptureFrame,
    DetectRaidNames,
    Shutdown,
}

impl Queued for OverlayCommand {
    type Slot = Discriminant<OverlayData>;

    fn slot(&self) -> Option<Self::Slot> {
        match self {
            Self::UpdateData(data) => snapshot_slot(data),
            _ => None,
        }
    }
}

/// `None` for data that adds to what the overlay shows instead of replacing it
pub fn snapshot_slot(data: &OverlayData) -> Option<Discriminant<OverlayData>> {
    match data {
        OverlayData::Alerts(_) | OverlayData::AbilityCast(_) => None,
        // An empty frame replacing it would not clear the bar
        OverlayData::BossHealth(data) if data.force_clear => None,
        data => Some(discriminant(data)),
    }
}

#[derive(Debug, Clone)]
pub struct PositionEvent {
    pub kind: OverlayType,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub monitor_id: Option<String>,
    /// For relative position calculation
    pub monitor_x: i32,
    pub monitor_y: i32,
}

// ─────────────────────────────────────────────────────────────────────────────
// Overlay Handle
// ─────────────────────────────────────────────────────────────────────────────

pub struct OverlayHandle {
    pub tx: Sender<OverlayCommand>,
    pub handle: JoinHandle<()>,
    pub kind: OverlayType,
    pub registry_action_rx: Option<std::sync::mpsc::Receiver<baras_overlay::RaidRegistryAction>>,
}

// ─────────────────────────────────────────────────────────────────────────────
// Overlay State
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Default)]
pub struct OverlayState {
    pub overlays: HashMap<OverlayType, OverlayHandle>,
    pub move_mode: bool,
    /// Unsaved settings the settings panel is previewing; overlays spawned
    /// meanwhile use them (cleared by `refresh_settings`)
    pub preview: Option<baras_types::OverlaySettings>,
    /// Found off screen when last shown
    pub offscreen: Vec<OverlayType>,
    /// Where each overlay was placed when move mode started: one elsewhere on save was dragged
    pub placed: HashMap<OverlayType, (i32, i32, u32, u32)>,
}

impl std::fmt::Debug for OverlayState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OverlayState")
            .field("overlays", &self.overlays.keys().collect::<Vec<_>>())
            .field("move_mode", &self.move_mode)
            .finish()
    }
}

impl OverlayState {
    pub fn is_running(&self, kind: OverlayType) -> bool {
        self.overlays.contains_key(&kind)
    }

    pub fn any_running(&self) -> bool {
        !self.overlays.is_empty()
    }

    pub fn get_tx(&self, kind: OverlayType) -> Option<&Sender<OverlayCommand>> {
        self.overlays.get(&kind).map(|h| &h.tx)
    }

    pub fn all_txs(&self) -> Vec<&Sender<OverlayCommand>> {
        self.overlays.values().map(|h| &h.tx).collect()
    }

    pub fn running_metric_types(&self) -> Vec<MetricType> {
        self.overlays
            .keys()
            .filter_map(|k| match k {
                OverlayType::Metric(ot) => Some(*ot),
                _ => None,
            })
            .collect()
    }

    pub fn insert(&mut self, handle: OverlayHandle) {
        self.overlays.insert(handle.kind, handle);
    }

    pub fn remove(&mut self, kind: OverlayType) -> Option<OverlayHandle> {
        self.overlays.remove(&kind)
    }

    pub fn drain(&mut self) -> Vec<OverlayHandle> {
        self.overlays.drain().map(|(_, h)| h).collect()
    }

    pub fn all_overlays(&self) -> Vec<(OverlayType, &Sender<OverlayCommand>)> {
        self.overlays.iter().map(|(k, h)| (*k, &h.tx)).collect()
    }

    pub fn running_overlays(&self) -> Vec<OverlayType> {
        self.overlays.keys().copied().collect()
    }

    pub fn set_move_mode(&mut self, enabled: bool) {
        self.move_mode = enabled;
        // The caller broadcasts to overlays (needs async context)
    }
}
