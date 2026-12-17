//! Overlay spawning and lifecycle management
//!
//! Generic spawn function and factory functions for creating overlays.
//!
//! # Important: Threading Model
//!
//! On Windows, HWND handles must be used from the thread that created them.
//! The Win32 message queue is tied to the creating thread, so SetWindowLongPtrW,
//! PeekMessageW, and other window operations fail when called from a different thread.
//!
//! On macOS, AppKit requires all window operations on the main thread. We use
//! GCD (dispatch crate) to run overlay operations on the main queue while keeping
//! our thread structure for command processing.
//!
//! To handle this, overlays are created INSIDE the spawned thread via a factory
//! function, not passed as pre-created objects.

use std::thread::{self, JoinHandle};
use tokio::sync::mpsc::{self, Sender};

#[cfg(target_os = "macos")]
use std::ptr;

/// Wrapper for raw pointer that implements Send + Sync.
/// SAFETY: Only used for macOS overlay dispatch where all actual access
/// happens on the main thread via exec_sync. The pointer is never
/// dereferenced from multiple threads - all access is serialized through
/// the main queue.
#[cfg(target_os = "macos")]
struct SendPtr<T>(*mut T);

#[cfg(target_os = "macos")]
impl<T> SendPtr<T> {
    fn get(self) -> *mut T {
        self.0
    }

    fn is_null(self) -> bool {
        self.0.is_null()
    }
}

// Manual Copy/Clone impl to avoid T: Copy bound from derive
#[cfg(target_os = "macos")]
impl<T> Clone for SendPtr<T> {
    fn clone(&self) -> Self {
        *self
    }
}

#[cfg(target_os = "macos")]
impl<T> Copy for SendPtr<T> {}

#[cfg(target_os = "macos")]
unsafe impl<T> Send for SendPtr<T> {}

#[cfg(target_os = "macos")]
unsafe impl<T> Sync for SendPtr<T> {}

use baras_core::context::{
    AlertsOverlayConfig, BossHealthConfig, ChallengeOverlayConfig, OverlayAppearanceConfig, OverlayPositionConfig,
    PersonalOverlayConfig, TimerOverlayConfig,
};
use baras_overlay::{
    AbilityCastOverlay, AlertsOverlay, BossHealthOverlay, BossPriorityOverlay, ChallengeOverlay, CombatTimeOverlay,
    CooldownOverlay, DotTrackerOverlay, EffectsABOverlay, MetricOverlay, NotesOverlay, OperationTimerOverlay, Overlay,
    OverlayConfig, PersonalOverlay, PvpScorecardOverlay, RaidOverlay, RaidRegistryAction, TimerOverlay,
};
use baras_types::{
    AbilityCastOverlayConfig, ClassIconMode, CombatTimeOverlayConfig, CooldownTrackerConfig, DotTrackerConfig,
    EffectsConfig, NotesOverlayConfig, OperationTimerOverlayConfig, RaidOverlaySettings,
};

use super::state::{OverlayCommand, OverlayHandle, PositionEvent};
use baras_types::{MetricType, OverlayType};

/// Locked redraw rate of the countdown overlays (`OverlayType::is_animated`),
/// read by every overlay thread each loop; set from `AppConfig::overlay_fps`
static OVERLAY_FPS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(10);

pub fn set_overlay_fps(fps: u8) {
    OVERLAY_FPS.store(u32::from(fps.clamp(5, 30)), std::sync::atomic::Ordering::Relaxed);
}

/// Sleep between polls while locked
fn locked_sleep_ms(kind: OverlayType) -> u64 {
    if kind.is_animated() {
        1000 / u64::from(OVERLAY_FPS.load(std::sync::atomic::Ordering::Relaxed))
    } else {
        100
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Generic Spawn Function
// ─────────────────────────────────────────────────────────────────────────────

/// Spawn an overlay using a factory function that creates it inside the thread.
///
/// This is critical for Windows where HWND must be created and used on the same thread.
/// The factory function is called inside the spawned thread, ensuring the window
/// handle's message queue is tied to the correct thread.
///
/// Returns `Err` if overlay creation fails (confirmed via channel from spawned thread).
///
/// This unified event loop handles:
/// - Command processing (move mode, data updates, config updates, position queries)
/// - Window event polling
/// - Render scheduling based on interaction state
/// - Resize corner state tracking
/// - Registry action forwarding (for raid overlay)
#[cfg(not(target_os = "macos"))]
pub fn spawn_overlay_with_factory<O, F>(
    create_overlay: F,
    kind: OverlayType,
    registry_action_tx: Option<std::sync::mpsc::Sender<RaidRegistryAction>>,
) -> Result<(Sender<OverlayCommand>, JoinHandle<()>), String>
where
    O: Overlay,
    F: FnOnce() -> Result<O, String> + Send + 'static,
{
    let (tx, mut rx) = mpsc::channel::<OverlayCommand>(32);

    // Use a oneshot channel to get creation result back from spawned thread
    let (confirm_tx, confirm_rx) = std::sync::mpsc::channel::<Result<(), String>>();

    let handle = thread::spawn(move || {
        // Create the overlay INSIDE this thread - critical for Windows HWND threading
        let mut overlay = match create_overlay() {
            Ok(o) => {
                let _ = confirm_tx.send(Ok(()));
                o
            }
            Err(e) => {
                let _ = confirm_tx.send(Err(e));
                return;
            }
        };

        // Hold the first frame until the manager's initial window style arrives
        let mut first_cmd = rx.blocking_recv();
        let mut needs_render = true;
        let mut was_in_resize_corner = false;
        let mut was_resizing = false;

        loop {
            // Process all pending commands
            while let Some(cmd) = first_cmd.take().or_else(|| rx.try_recv().ok()) {
                match cmd {
                    OverlayCommand::SetMoveMode(enabled) => {
                        overlay.set_move_mode(enabled);
                        needs_render = true;
                    }
                    OverlayCommand::SetRearrangeMode(enabled) => {
                        overlay.set_rearrange_mode(enabled);
                        needs_render = true;
                    }
                    OverlayCommand::UpdateData(data) => {
                        if overlay.update_data(data) {
                            needs_render = true;
                        }
                    }
                    OverlayCommand::UpdateConfig(config) => {
                        overlay.update_config(config);
                        needs_render = true;
                    }
                    OverlayCommand::SetFontFamily(family) => {
                        overlay.frame_mut().set_font_family(&family);
                        overlay.invalidate();
                        needs_render = true;
                    }
                    OverlayCommand::SetFrameStyle(style) => {
                        overlay.frame_mut().set_style(style);
                        overlay.invalidate();
                        needs_render = true;
                    }
                    OverlayCommand::SetScale(scale) => {
                        overlay.frame_mut().set_fixed_scale(scale);
                        overlay.invalidate();
                        needs_render = true;
                    }
                    OverlayCommand::SetPosition(x, y) => {
                        overlay.frame_mut().window_mut().set_position(x, y);
                        needs_render = true;
                    }
                    OverlayCommand::SetSize(w, h) => {
                        overlay.frame_mut().window_mut().set_size(w, h);
                        overlay.invalidate();
                        needs_render = true;
                    }
                    OverlayCommand::GetPosition(response_tx) => {
                        let pos = overlay.position();
                        let current_monitor = overlay.frame().window().current_monitor();
                        let (monitor_id, monitor_x, monitor_y) =
                            current_monitor.map(|m| (Some(m.id), m.x, m.y)).unwrap_or((None, 0, 0));
                        let _ = response_tx.send(PositionEvent {
                            kind,
                            x: pos.x,
                            y: pos.y,
                            width: pos.width,
                            height: pos.height,
                            monitor_id,
                            monitor_x,
                            monitor_y,
                        });
                    }
                    OverlayCommand::CaptureFrame => {
                        crate::stream_overlay::capture_overlay(kind, &mut overlay);
                    }
                    OverlayCommand::DetectRaidNames => {
                        overlay.request_raid_detection();
                        needs_render = true;
                    }
                    OverlayCommand::Shutdown => {
                        crate::stream_overlay::remove_frame(kind);
                        return;
                    }
                }
            }

            // Poll window events (returns false if window should close)
            if !overlay.poll_events() {
                break;
            }

            // Forward any pending registry actions to the service
            if let Some(ref tx) = registry_action_tx {
                for action in overlay.take_pending_registry_actions() {
                    let _ = tx.send(action);
                }
            }

            for step in overlay.take_pending_steps() {
                super::steps::send(kind, step);
            }

            // Check if overlay's internal state requires a render (e.g., click handling)
            if overlay.needs_render() | overlay.frame_mut().take_stepper_dirty() {
                needs_render = true;
            }

            // Check for pending resize
            if overlay.frame().window().pending_size().is_some() {
                needs_render = true;
            }

            // Clear position dirty flag (position is saved on lock, not continuously)
            let _ = overlay.take_position_dirty();

            // Check if resize corner state changed (need to show/hide grip)
            let in_resize_corner = overlay.in_resize_corner();
            let is_resizing = overlay.is_resizing();
            if in_resize_corner != was_in_resize_corner || is_resizing != was_resizing {
                needs_render = true;
                was_in_resize_corner = in_resize_corner;
                was_resizing = is_resizing;
            }

            let is_interactive = overlay.is_interactive();

            if needs_render {
                overlay.render();
                crate::stream_overlay::capture_overlay(kind, &mut overlay);
                needs_render = false;
            }

            // Locked: the user's rate for countdown overlays, 10/sec for the rest
            // (visual-change detection skips redundant renders either way).
            // Interactive: 60 FPS for responsive dragging
            let sleep_ms = if is_interactive { 16 } else { locked_sleep_ms(kind) };
            thread::sleep(std::time::Duration::from_millis(sleep_ms));
        }

        crate::stream_overlay::remove_frame(kind);
    });

    // Wait for confirmation from the spawned thread
    match confirm_rx.recv() {
        Ok(Ok(())) => Ok((tx, handle)),
        Ok(Err(e)) => Err(e),
        Err(_) => Err("Overlay thread exited before confirming creation".to_string()),
    }
}

/// macOS-specific overlay spawning using GCD for main thread dispatch.
///
/// AppKit requires all window operations on the main thread. This version:
/// 1. Creates the overlay on the main thread via dispatch
/// 2. Keeps a background thread for timing and the JoinHandle abstraction
/// 3. Dispatches all overlay operations (poll_events, render, etc.) to main queue
///
/// Uses raw pointers to manage the overlay across thread boundaries safely,
/// since all actual access happens on the main thread via exec_sync.
#[cfg(target_os = "macos")]
pub fn spawn_overlay_with_factory<O, F>(
    create_overlay: F,
    kind: OverlayType,
    registry_action_tx: Option<std::sync::mpsc::Sender<RaidRegistryAction>>,
) -> Result<(Sender<OverlayCommand>, JoinHandle<()>), String>
where
    O: Overlay,
    F: FnOnce() -> Result<O, String> + Send + 'static,
{
    let (tx, mut rx) = mpsc::channel::<OverlayCommand>(32);

    // Use a oneshot channel to get creation result back from spawned thread
    let (confirm_tx, confirm_rx) = std::sync::mpsc::channel::<Result<(), String>>();

    let handle = thread::spawn(move || {
        // Create the overlay on the main thread via GCD
        // Returns a raw pointer wrapped in SendPtr since we can't move the overlay between threads
        let overlay_ptr: SendPtr<O> = dispatch::Queue::main().exec_sync(move || match create_overlay() {
            Ok(o) => {
                let _ = confirm_tx.send(Ok(()));
                SendPtr(Box::into_raw(Box::new(o)))
            }
            Err(e) => {
                let _ = confirm_tx.send(Err(e));
                SendPtr(ptr::null_mut())
            }
        });

        if overlay_ptr.is_null() {
            return;
        }

        // Hold the first frame until the manager's initial window style arrives
        let mut first_cmd = rx.blocking_recv();
        let mut needs_render = true;
        let mut was_in_resize_corner = false;
        let mut was_resizing = false;

        loop {
            // Process all pending commands - dispatch each to main thread
            while let Some(cmd) = first_cmd.take().or_else(|| rx.try_recv().ok()) {
                match cmd {
                    OverlayCommand::SetMoveMode(enabled) => {
                        dispatch::Queue::main().exec_sync(move || {
                            // SAFETY: overlay_ptr is valid and we're on main thread
                            let overlay = unsafe { &mut *overlay_ptr.get() };
                            overlay.set_move_mode(enabled);
                        });
                        needs_render = true;
                    }
                    OverlayCommand::SetRearrangeMode(enabled) => {
                        dispatch::Queue::main().exec_sync(move || {
                            let overlay = unsafe { &mut *overlay_ptr.get() };
                            overlay.set_rearrange_mode(enabled);
                        });
                        needs_render = true;
                    }
                    OverlayCommand::UpdateData(data) => {
                        let updated = dispatch::Queue::main().exec_sync(move || {
                            let overlay = unsafe { &mut *overlay_ptr.get() };
                            overlay.update_data(data)
                        });
                        if updated {
                            needs_render = true;
                        }
                    }
                    OverlayCommand::UpdateConfig(config) => {
                        dispatch::Queue::main().exec_sync(move || {
                            let overlay = unsafe { &mut *overlay_ptr.get() };
                            overlay.update_config(config);
                        });
                        needs_render = true;
                    }
                    OverlayCommand::SetFontFamily(family) => {
                        dispatch::Queue::main().exec_sync(move || {
                            let overlay = unsafe { &mut *overlay_ptr.get() };
                            overlay.frame_mut().set_font_family(&family);
                            overlay.invalidate();
                        });
                        needs_render = true;
                    }
                    OverlayCommand::SetFrameStyle(style) => {
                        dispatch::Queue::main().exec_sync(move || {
                            let overlay = unsafe { &mut *overlay_ptr.get() };
                            overlay.frame_mut().set_style(style);
                            overlay.invalidate();
                        });
                        needs_render = true;
                    }
                    OverlayCommand::SetScale(scale) => {
                        dispatch::Queue::main().exec_sync(move || {
                            let overlay = unsafe { &mut *overlay_ptr.get() };
                            overlay.frame_mut().set_fixed_scale(scale);
                            overlay.invalidate();
                        });
                        needs_render = true;
                    }
                    OverlayCommand::SetPosition(x, y) => {
                        dispatch::Queue::main().exec_sync(move || {
                            let overlay = unsafe { &mut *overlay_ptr.get() };
                            overlay.frame_mut().window_mut().set_position(x, y);
                        });
                        needs_render = true;
                    }
                    OverlayCommand::SetSize(w, h) => {
                        dispatch::Queue::main().exec_sync(move || {
                            let overlay = unsafe { &mut *overlay_ptr.get() };
                            overlay.frame_mut().window_mut().set_size(w, h);
                            overlay.invalidate();
                        });
                        needs_render = true;
                    }
                    OverlayCommand::GetPosition(response_tx) => {
                        let event = dispatch::Queue::main().exec_sync(move || {
                            let overlay = unsafe { &*overlay_ptr.get() };
                            let pos = overlay.position();
                            let current_monitor = overlay.frame().window().current_monitor();
                            let (monitor_id, monitor_x, monitor_y) =
                                current_monitor.map(|m| (Some(m.id), m.x, m.y)).unwrap_or((None, 0, 0));
                            PositionEvent {
                                kind,
                                x: pos.x,
                                y: pos.y,
                                width: pos.width,
                                height: pos.height,
                                monitor_id,
                                monitor_x,
                                monitor_y,
                            }
                        });
                        let _ = response_tx.send(event);
                    }
                    OverlayCommand::CaptureFrame => {
                        dispatch::Queue::main().exec_sync(move || {
                            let overlay = unsafe { &mut *overlay_ptr.get() };
                            crate::stream_overlay::capture_overlay(kind, overlay);
                        });
                    }
                    OverlayCommand::DetectRaidNames => {
                        dispatch::Queue::main().exec_sync(move || {
                            let overlay = unsafe { &mut *overlay_ptr.get() };
                            overlay.request_raid_detection();
                        });
                        needs_render = true;
                    }
                    OverlayCommand::Shutdown => {
                        crate::stream_overlay::remove_frame(kind);
                        // Clean up overlay on main thread before returning
                        dispatch::Queue::main().exec_sync(move || {
                            let _ = unsafe { Box::from_raw(overlay_ptr.get()) };
                        });
                        return;
                    }
                }
            }

            // Poll window events on main thread (returns false if window should close)
            let should_continue = dispatch::Queue::main().exec_sync(move || {
                let overlay = unsafe { &mut *overlay_ptr.get() };
                overlay.poll_events()
            });

            if !should_continue {
                break;
            }

            // Forward any pending registry actions to the service
            if let Some(ref tx) = registry_action_tx {
                let actions = dispatch::Queue::main().exec_sync(move || {
                    let overlay = unsafe { &mut *overlay_ptr.get() };
                    overlay.take_pending_registry_actions()
                });
                for action in actions {
                    let _ = tx.send(action);
                }
            }

            let steps = dispatch::Queue::main().exec_sync(move || {
                let overlay = unsafe { &mut *overlay_ptr.get() };
                overlay.take_pending_steps()
            });
            for step in steps {
                super::steps::send(kind, step);
            }

            // Check if overlay's internal state requires a render
            let overlay_needs_render = dispatch::Queue::main().exec_sync(move || {
                let overlay = unsafe { &mut *overlay_ptr.get() };
                overlay.needs_render() | overlay.frame_mut().take_stepper_dirty()
            });
            if overlay_needs_render {
                needs_render = true;
            }

            // Check for pending resize
            let has_pending_size = dispatch::Queue::main().exec_sync(move || {
                let overlay = unsafe { &*overlay_ptr.get() };
                overlay.frame().window().pending_size().is_some()
            });
            if has_pending_size {
                needs_render = true;
            }

            // Clear position dirty flag
            dispatch::Queue::main().exec_sync(move || {
                let overlay = unsafe { &mut *overlay_ptr.get() };
                let _ = overlay.take_position_dirty();
            });

            // Check if resize corner state changed
            let (in_resize_corner, is_resizing) = dispatch::Queue::main().exec_sync(move || {
                let overlay = unsafe { &*overlay_ptr.get() };
                (overlay.in_resize_corner(), overlay.is_resizing())
            });
            if in_resize_corner != was_in_resize_corner || is_resizing != was_resizing {
                needs_render = true;
                was_in_resize_corner = in_resize_corner;
                was_resizing = is_resizing;
            }

            let is_interactive = dispatch::Queue::main().exec_sync(move || {
                let overlay = unsafe { &*overlay_ptr.get() };
                overlay.is_interactive()
            });

            if needs_render {
                dispatch::Queue::main().exec_sync(move || {
                    let overlay = unsafe { &mut *overlay_ptr.get() };
                    overlay.render();
                    crate::stream_overlay::capture_overlay(kind, overlay);
                });
                needs_render = false;
            }

            // Sleep on background thread (doesn't block main thread)
            // Locked: see `locked_sleep_ms`; interactive: 60 FPS
            let sleep_ms = if is_interactive { 16 } else { locked_sleep_ms(kind) };
            thread::sleep(std::time::Duration::from_millis(sleep_ms));
        }

        // Clean up overlay on main thread
        dispatch::Queue::main().exec_sync(move || {
            let _ = unsafe { Box::from_raw(overlay_ptr.get()) };
        });
        crate::stream_overlay::remove_frame(kind);
    });

    // Wait for confirmation from the spawned thread
    match confirm_rx.recv() {
        Ok(Ok(())) => Ok((tx, handle)),
        Ok(Err(e)) => Err(e),
        Err(_) => Err("Overlay thread exited before confirming creation".to_string()),
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Factory Functions
// ─────────────────────────────────────────────────────────────────────────────

/// Window placement for an overlay. The position is relative to its monitor:
/// layer-shell margins on Wayland, converted to absolute on Windows.
fn window_config(kind: OverlayType, position: &OverlayPositionConfig) -> OverlayConfig {
    OverlayConfig {
        x: position.x,
        y: position.y,
        width: position.width,
        height: position.height,
        namespace: kind.namespace().to_string(),
        snap_to_grid: true,
        click_through: true,
        target_monitor_id: position.monitor_id.clone(),
    }
}

/// Spawn an overlay that sends nothing back to the service
fn spawn_simple<O: Overlay>(
    kind: OverlayType,
    factory: impl FnOnce() -> Result<O, String> + Send + 'static,
) -> Result<OverlayHandle, String> {
    let (tx, handle) = spawn_overlay_with_factory(factory, kind, None)?;
    Ok(OverlayHandle {
        tx,
        handle,
        kind,
        registry_action_rx: None,
    })
}

/// Create and spawn a metric overlay
///
/// Position is stored as relative to the saved monitor. On Wayland with layer-shell,
/// positions are used directly as margins from the output's top-left corner.
/// The target_monitor_id binds the surface to the correct output.
///
/// The overlay is created inside the spawned thread to ensure Windows HWND
/// threading requirements are satisfied.
pub fn create_metric_overlay(
    overlay_type: MetricType,
    position: OverlayPositionConfig,
    appearance: OverlayAppearanceConfig,
    show_empty_bars: bool,
    stack_from_bottom: bool,
    scaling_factor: f32,
    icon_mode: ClassIconMode,
    font_scale: f32,
    dynamic_background: bool,
    show_background_bar: bool,
    gradient_intensity: f32,
) -> Result<OverlayHandle, String> {
    // Position is already relative to the monitor - pass directly
    // On Wayland: used as layer-shell margins
    // On Windows: will be converted to absolute using monitor position
    let title = overlay_type.label().to_string();
    let kind = OverlayType::Metric(overlay_type);

    // Create a factory closure that will be called inside the spawned thread
    let config = window_config(kind, &position);
    let factory = move || {
        MetricOverlay::new(
            config,
            &title,
            appearance,
            show_empty_bars,
            stack_from_bottom,
            scaling_factor,
            icon_mode,
            font_scale,
            dynamic_background,
            show_background_bar,
            gradient_intensity,
        )
        .map_err(|e| format!("Failed to create {} overlay: {}", title, e))
    };

    spawn_simple(kind, factory)
}

/// Create and spawn the personal overlay
///
/// Position is stored as relative to the saved monitor. On Wayland with layer-shell,
/// positions are used directly as margins from the output's top-left corner.
/// The target_monitor_id binds the surface to the correct output.
///
/// The overlay is created inside the spawned thread to ensure Windows HWND
/// threading requirements are satisfied.
pub fn create_personal_overlay(
    position: OverlayPositionConfig,
    personal_config: PersonalOverlayConfig,
) -> Result<OverlayHandle, String> {
    // Position is already relative to the monitor - pass directly
    let kind = OverlayType::Personal;

    // Create a factory closure that will be called inside the spawned thread
    let config = window_config(kind, &position);
    let factory = move || {
        PersonalOverlay::new(config, personal_config).map_err(|e| format!("Failed to create personal overlay: {}", e))
    };

    spawn_simple(kind, factory)
}

/// Create and spawn the raid frames overlay (starts with empty frames)
///
/// Returns an OverlayHandle with a registry_action_rx receiver for processing
/// swap/clear actions from the overlay.
pub fn create_raid_overlay(
    position: OverlayPositionConfig,
    raid_config: RaidOverlaySettings,
) -> Result<OverlayHandle, String> {
    let kind = OverlayType::Raid;

    // Create channel for registry actions (overlay → service)
    let (registry_tx, registry_rx) = std::sync::mpsc::channel::<RaidRegistryAction>();

    let config = OverlayConfig {
        snap_to_grid: false,
        ..window_config(kind, &position)
    };
    let factory =
        move || RaidOverlay::new(config, raid_config).map_err(|e| format!("Failed to create raid overlay: {}", e));

    let (tx, handle) = spawn_overlay_with_factory(factory, kind, Some(registry_tx))?;

    Ok(OverlayHandle {
        tx,
        handle,
        kind,
        registry_action_rx: Some(registry_rx),
    })
}

/// Create and spawn the boss health bar overlay
pub fn create_boss_health_overlay(
    position: OverlayPositionConfig,
    boss_config: BossHealthConfig,
) -> Result<OverlayHandle, String> {
    let kind = OverlayType::BossHealth;

    let config = window_config(kind, &position);
    let factory = move || {
        BossHealthOverlay::new(config, boss_config).map_err(|e| format!("Failed to create boss health overlay: {}", e))
    };

    spawn_simple(kind, factory)
}

/// Create and spawn the Timers A countdown overlay
pub fn create_timers_a_overlay(
    position: OverlayPositionConfig,
    timer_config: TimerOverlayConfig,
) -> Result<OverlayHandle, String> {
    let kind = OverlayType::TimersA;

    let config = window_config(kind, &position);
    let factory = move || {
        TimerOverlay::new(config, timer_config, "Timers A")
            .map_err(|e| format!("Failed to create Timers A overlay: {}", e))
    };

    spawn_simple(kind, factory)
}

/// Create and spawn the Timers B countdown overlay
pub fn create_timers_b_overlay(
    position: OverlayPositionConfig,
    timer_config: TimerOverlayConfig,
) -> Result<OverlayHandle, String> {
    let kind = OverlayType::TimersB;

    let config = window_config(kind, &position);
    let factory = move || {
        TimerOverlay::new(config, timer_config, "Timers B")
            .map_err(|e| format!("Failed to create Timers B overlay: {}", e))
    };

    spawn_simple(kind, factory)
}

/// Create and spawn the challenges overlay
pub fn create_challenges_overlay(
    position: OverlayPositionConfig,
    challenge_config: ChallengeOverlayConfig,
) -> Result<OverlayHandle, String> {
    let kind = OverlayType::Challenges;

    let config = window_config(kind, &position);
    let factory = move || {
        ChallengeOverlay::new(config, challenge_config)
            .map_err(|e| format!("Failed to create challenges overlay: {}", e))
    };

    spawn_simple(kind, factory)
}

/// Create and spawn the alerts overlay
pub fn create_alerts_overlay(
    position: OverlayPositionConfig,
    alerts_config: AlertsOverlayConfig,
) -> Result<OverlayHandle, String> {
    let kind = OverlayType::Alerts;

    let config = window_config(kind, &position);
    let factory = move || {
        AlertsOverlay::new(config, alerts_config).map_err(|e| format!("Failed to create alerts overlay: {}", e))
    };

    spawn_simple(kind, factory)
}

/// Create and spawn an Effects A/B/C overlay
pub fn create_effects_overlay(
    kind: OverlayType,
    title: &'static str,
    position: OverlayPositionConfig,
    effects_config: EffectsConfig,
) -> Result<OverlayHandle, String> {
    let config = window_config(kind, &position);
    let factory = move || {
        EffectsABOverlay::new(config, effects_config, title)
            .map_err(|e| format!("Failed to create {} overlay: {}", title, e))
    };

    spawn_simple(kind, factory)
}

/// Create and spawn a cooldowns tracker overlay (A or B)
pub fn create_cooldowns_overlay(
    kind: OverlayType,
    position: OverlayPositionConfig,
    cooldowns_config: CooldownTrackerConfig,
) -> Result<OverlayHandle, String> {
    let config = window_config(kind, &position);
    let factory = move || {
        CooldownOverlay::new(config, cooldowns_config).map_err(|e| format!("Failed to create cooldowns overlay: {}", e))
    };

    spawn_simple(kind, factory)
}

/// Create and spawn the DOT tracker overlay
pub fn create_dot_tracker_overlay(
    position: OverlayPositionConfig,
    dot_config: DotTrackerConfig,
) -> Result<OverlayHandle, String> {
    let kind = OverlayType::DotTracker;

    let config = window_config(kind, &position);
    let factory = move || {
        DotTrackerOverlay::new(config, dot_config).map_err(|e| format!("Failed to create DOT tracker overlay: {}", e))
    };

    spawn_simple(kind, factory)
}

/// Create and spawn the enemy HP frames overlay (PvP)
pub fn create_enemy_frames_overlay(
    position: OverlayPositionConfig,
    ef_config: baras_types::EnemyFramesConfig,
    class_colors: baras_types::ClassColorConfig,
) -> Result<OverlayHandle, String> {
    let kind = OverlayType::EnemyFrames;

    let config = window_config(kind, &position);
    let factory = move || {
        baras_overlay::EnemyFramesOverlay::new(config, ef_config, class_colors)
            .map_err(|e| format!("Failed to create enemy frames overlay: {}", e))
    };

    spawn_simple(kind, factory)
}

/// Create and spawn the notes overlay
pub fn create_notes_overlay(
    position: OverlayPositionConfig,
    notes_config: NotesOverlayConfig,
) -> Result<OverlayHandle, String> {
    let kind = OverlayType::Notes;

    let config = window_config(kind, &position);
    let factory =
        move || NotesOverlay::new(config, notes_config).map_err(|e| format!("Failed to create notes overlay: {}", e));

    spawn_simple(kind, factory)
}

/// Create and spawn the ability cast overlay
pub fn create_ability_cast_overlay(
    position: OverlayPositionConfig,
    ac_config: AbilityCastOverlayConfig,
) -> Result<OverlayHandle, String> {
    let kind = OverlayType::AbilityCast;

    let config = window_config(kind, &position);
    let factory = move || {
        AbilityCastOverlay::new(config, ac_config).map_err(|e| format!("Failed to create ability cast overlay: {}", e))
    };

    spawn_simple(kind, factory)
}

/// Create and spawn the combat time overlay
pub fn create_combat_time_overlay(
    position: OverlayPositionConfig,
    ct_config: CombatTimeOverlayConfig,
) -> Result<OverlayHandle, String> {
    let kind = OverlayType::CombatTime;

    let config = window_config(kind, &position);
    let factory = move || {
        CombatTimeOverlay::new(config, ct_config).map_err(|e| format!("Failed to create combat time overlay: {}", e))
    };

    spawn_simple(kind, factory)
}

/// Create and spawn the PvP scorecard overlay
pub fn create_pvp_scorecard_overlay(
    position: OverlayPositionConfig,
    cfg: &baras_types::PvpScorecardOverlayConfig,
) -> Result<OverlayHandle, String> {
    let kind = OverlayType::PvpScorecard;
    let overlay_config = cfg.clone();
    let config = window_config(kind, &position);
    let factory = move || {
        PvpScorecardOverlay::new(config, overlay_config)
            .map_err(|e| format!("Failed to create PvP scorecard overlay: {}", e))
    };
    spawn_simple(kind, factory)
}

/// Create and spawn the operation timer overlay
pub fn create_operation_timer_overlay(
    position: OverlayPositionConfig,
    ot_config: OperationTimerOverlayConfig,
) -> Result<OverlayHandle, String> {
    let kind = OverlayType::OperationTimer;

    let config = window_config(kind, &position);
    let factory = move || {
        OperationTimerOverlay::new(config, ot_config)
            .map_err(|e| format!("Failed to create operation timer overlay: {}", e))
    };

    spawn_simple(kind, factory)
}

/// Create and spawn the boss priority overlay
pub fn create_boss_priority_overlay(
    position: OverlayPositionConfig,
    bp_config: baras_types::BossPriorityOverlayConfig,
) -> Result<OverlayHandle, String> {
    let kind = OverlayType::BossPriority;
    let config = window_config(kind, &position);
    let factory = move || {
        BossPriorityOverlay::new(config, bp_config).map_err(|e| format!("Failed to create boss priority overlay: {e}"))
    };
    spawn_simple(kind, factory)
}
