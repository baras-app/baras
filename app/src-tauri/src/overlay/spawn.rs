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

use std::thread;
use tokio::sync::mpsc;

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

use baras_core::context::{OverlayPositionConfig, OverlaySettings};
use baras_overlay::{
    AbilityCastOverlay, AlertsOverlay, BossHealthOverlay, BossPriorityOverlay, ChallengeOverlay, CombatTimeOverlay,
    CooldownOverlay, DotTrackerOverlay, EffectsOverlay, EnemyFramesOverlay, MetricOverlay, NotesOverlay,
    OperationTimerOverlay, Overlay, OverlayConfig, PersonalOverlay, PlatformError, PvpScorecardOverlay, RaidOverlay,
    RaidRegistryAction, TimerOverlay,
};

use super::get_appearance_for_type;
use super::state::{OverlayCommand, OverlayHandle, PositionEvent};
use baras_types::OverlayType;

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

/// An overlay whose thread is started and whose window is being created. Commands
/// sent meanwhile are queued for it.
pub struct PendingOverlay {
    pub handle: OverlayHandle,
    created: std::sync::mpsc::Receiver<Result<(), String>>,
}

impl PendingOverlay {
    /// Wait for the window. On failure the thread has already ended.
    pub fn wait(self) -> Result<OverlayHandle, String> {
        match self.created.recv() {
            Ok(Ok(())) => Ok(self.handle),
            Ok(Err(e)) => Err(e),
            Err(_) => Err("Overlay thread exited before confirming creation".to_string()),
        }
    }
}

/// Spawn an overlay using a factory function that creates it inside the thread.
///
/// This is critical for Windows where HWND must be created and used on the same thread.
/// The factory function is called inside the spawned thread, ensuring the window
/// handle's message queue is tied to the correct thread.
///
/// Returns as soon as the thread is started: `PendingOverlay::wait` reports whether the
/// window was created.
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
) -> PendingOverlay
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

    PendingOverlay {
        handle: OverlayHandle {
            tx,
            handle,
            kind,
            registry_action_rx: None,
        },
        created: confirm_rx,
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
) -> PendingOverlay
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

    PendingOverlay {
        handle: OverlayHandle {
            tx,
            handle,
            kind,
            registry_action_rx: None,
        },
        created: confirm_rx,
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Overlay Construction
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

/// Start an overlay thread around the given constructor
fn start<O: Overlay>(
    kind: OverlayType,
    registry_action_tx: Option<std::sync::mpsc::Sender<RaidRegistryAction>>,
    create: impl FnOnce() -> Result<O, PlatformError> + Send + 'static,
) -> PendingOverlay {
    let factory = move || create().map_err(|e| format!("Failed to create {} overlay: {e}", kind.label()));
    spawn_overlay_with_factory(factory, kind, registry_action_tx)
}

/// Start the thread of the given overlay with its saved position and settings,
/// without waiting for its window.
///
/// The overlay is built inside that thread (see the threading notes above), so each
/// arm moves the settings its constructor takes into a closure.
pub fn spawn_overlay(kind: OverlayType, settings: &OverlaySettings) -> PendingOverlay {
    let window = window_config(kind, &settings.get_position(kind.config_key()));
    let title = match kind {
        OverlayType::Metric(metric) => metric.title(),
        _ => kind.label(),
    };

    match kind {
        OverlayType::Metric(metric_type) => {
            let appearance = get_appearance_for_type(settings, metric_type);
            let m = settings.metric_options_for(&appearance.overrides);
            start(kind, None, move || {
                MetricOverlay::new(
                    window,
                    title,
                    appearance,
                    m.show_empty_bars,
                    m.stack_from_bottom,
                    m.scaling_factor,
                    m.class_icon_mode,
                    m.dynamic_background,
                    m.show_background_bar,
                    m.gradient_intensity,
                )
            })
        }
        OverlayType::Personal => {
            let config = settings.personal_overlay.clone();
            start(kind, None, move || PersonalOverlay::new(window, config))
        }
        OverlayType::Raid => {
            // Swap and clear actions go from the overlay to the service
            let (registry_tx, registry_rx) = std::sync::mpsc::channel();
            let window = OverlayConfig {
                snap_to_grid: false,
                ..window
            };
            let config = settings.raid_overlay.clone();
            let mut overlay = start(kind, Some(registry_tx), move || RaidOverlay::new(window, config));
            overlay.handle.registry_action_rx = Some(registry_rx);
            overlay
        }
        OverlayType::BossHealth => {
            let config = settings.boss_health.clone();
            start(kind, None, move || BossHealthOverlay::new(window, config))
        }
        OverlayType::TimersA => {
            let config = settings.timers_a_overlay.clone();
            start(kind, None, move || TimerOverlay::new(window, config, title))
        }
        OverlayType::TimersB => {
            let config = settings.timers_b_overlay.clone();
            start(kind, None, move || TimerOverlay::new(window, config, title))
        }
        OverlayType::Challenges => {
            let config = settings.challenge_overlay.clone();
            start(kind, None, move || ChallengeOverlay::new(window, config))
        }
        OverlayType::Alerts => {
            let config = settings.alerts_overlay.clone();
            start(kind, None, move || AlertsOverlay::new(window, config))
        }
        OverlayType::EffectsA | OverlayType::EffectsB | OverlayType::EffectsC => {
            let config = match kind {
                OverlayType::EffectsA => settings.effects_a.clone(),
                OverlayType::EffectsB => settings.effects_b.clone(),
                _ => settings.effects_c.clone(),
            };
            start(kind, None, move || EffectsOverlay::new(window, config, title))
        }
        OverlayType::Cooldowns | OverlayType::CooldownsB => {
            let config = match kind {
                OverlayType::Cooldowns => settings.cooldown_tracker.clone(),
                _ => settings.cooldown_tracker_b.clone(),
            };
            start(kind, None, move || CooldownOverlay::new(window, config))
        }
        OverlayType::DotTracker => {
            let config = settings.dot_tracker.clone();
            start(kind, None, move || DotTrackerOverlay::new(window, config))
        }
        OverlayType::Notes => {
            let config = settings.notes_overlay.clone();
            start(kind, None, move || NotesOverlay::new(window, config))
        }
        OverlayType::CombatTime => {
            let config = settings.combat_time.clone();
            start(kind, None, move || CombatTimeOverlay::new(window, config))
        }
        OverlayType::AbilityCast => {
            let config = settings.ability_cast.clone();
            start(kind, None, move || AbilityCastOverlay::new(window, config))
        }
        OverlayType::PvpScorecard => {
            let config = settings.pvp_scorecard.clone();
            start(kind, None, move || PvpScorecardOverlay::new(window, config))
        }
        OverlayType::BossPriority => {
            let config = settings.boss_priority.clone();
            start(kind, None, move || BossPriorityOverlay::new(window, config))
        }
        OverlayType::OperationTimer => {
            let config = settings.operation_timer.clone();
            start(kind, None, move || OperationTimerOverlay::new(window, config))
        }
        OverlayType::EnemyFrames => {
            let config = settings.enemy_frames.clone();
            let class_colors = settings.class_colors.clone();
            start(kind, None, move || {
                EnemyFramesOverlay::new(window, config, class_colors)
            })
        }
    }
}
