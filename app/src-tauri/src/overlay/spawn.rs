//! Windows: HWND handles and their message queue are tied to the creating thread. macOS: AppKit
//! needs window operations on the main thread (run via GCD). So overlays are created INSIDE the
//! spawned thread via a factory function, not passed as pre-created objects.

use crate::mailbox::mailbox;
use std::ops::ControlFlow;
use std::thread;

#[cfg(target_os = "macos")]
use std::ptr;

/// SAFETY: macOS overlay dispatch only; all access is serialized on the main thread via exec_sync.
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

use baras_overlay::{
    AbilityCastOverlay, AlertsOverlay, BossHealthOverlay, BossPriorityOverlay, ChallengeOverlay, CombatTimeOverlay,
    CooldownOverlay, DotTrackerOverlay, EffectsOverlay, EnemyFramesOverlay, MetricOverlay, NotesOverlay,
    OperationTimerOverlay, Overlay, OverlayConfig, PersonalOverlay, PlatformError, PvpScorecardOverlay, RaidOverlay,
    RaidRegistryAction, TimerOverlay,
};

use super::OverlayManager;
use super::state::{OverlayCommand, OverlayHandle, PositionEvent};
use baras_types::{OverlayPositionConfig, OverlaySettings, OverlayType};

/// Read by every overlay thread each loop; set from `AppConfig::overlay_fps`
static OVERLAY_FPS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(30);

pub fn set_overlay_fps(fps: u8) {
    OVERLAY_FPS.store(u32::from(fps.clamp(5, 30)), std::sync::atomic::Ordering::Relaxed);
}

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

/// Commands sent meanwhile are queued for it.
pub struct PendingOverlay {
    pub handle: OverlayHandle,
    created: std::sync::mpsc::Receiver<Result<(), String>>,
}

impl PendingOverlay {
    /// On failure the thread has already ended.
    pub fn wait(self) -> Result<OverlayHandle, String> {
        match self.created.recv() {
            Ok(Ok(())) => Ok(self.handle),
            Ok(Err(e)) => Err(e),
            Err(_) => Err("Overlay thread exited before confirming creation".to_string()),
        }
    }
}

/// Breaks on shutdown, otherwise continues with whether a render is needed.
fn apply_command<O: Overlay>(overlay: &mut O, kind: OverlayType, cmd: OverlayCommand) -> ControlFlow<(), bool> {
    let render = match cmd {
        OverlayCommand::SetMoveMode(enabled) => {
            overlay.set_move_mode(enabled);
            true
        }
        OverlayCommand::SetRearrangeMode(enabled) => {
            overlay.set_rearrange_mode(enabled);
            true
        }
        OverlayCommand::UpdateData(data) => overlay.update_data(data),
        OverlayCommand::UpdateConfig(config) => {
            overlay.update_config(config);
            true
        }
        OverlayCommand::SetFontFamily(family) => {
            overlay.frame_mut().set_font_family(&family);
            overlay.invalidate();
            true
        }
        OverlayCommand::SetFrameStyle(style) => {
            overlay.frame_mut().set_style(style);
            overlay.invalidate();
            true
        }
        OverlayCommand::SetScale(scale) => {
            overlay.frame_mut().set_fixed_scale(scale);
            overlay.invalidate();
            true
        }
        OverlayCommand::SetBarGap(gap) => {
            overlay.frame_mut().set_bar_gap(gap);
            overlay.invalidate();
            true
        }
        OverlayCommand::SetPosition(x, y) => {
            overlay.frame_mut().window_mut().set_position(x, y);
            true
        }
        OverlayCommand::SetSize(w, h) => {
            overlay.frame_mut().window_mut().set_size(w, h);
            overlay.invalidate();
            true
        }
        OverlayCommand::GetPosition(response_tx) => {
            let pos = overlay.position();
            let (monitor_id, monitor_x, monitor_y) = overlay
                .frame()
                .window()
                .current_monitor()
                .map(|m| (Some(m.id), m.x, m.y))
                .unwrap_or((None, 0, 0));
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
            false
        }
        OverlayCommand::CaptureFrame => {
            crate::stream_overlay::capture_overlay(kind, overlay);
            false
        }
        OverlayCommand::DetectRaidNames => {
            overlay.request_raid_detection();
            true
        }
        OverlayCommand::Shutdown => {
            crate::stream_overlay::remove_frame(kind);
            return ControlFlow::Break(());
        }
    };
    ControlFlow::Continue(render)
}

/// Returns as soon as the thread is started: `PendingOverlay::wait` reports whether the
/// window was created.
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
    let (tx, mut rx) = mailbox::<OverlayCommand>(kind.config_key(), 32);

    let (confirm_tx, confirm_rx) = std::sync::mpsc::channel::<Result<(), String>>();

    let handle = thread::spawn(move || {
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
            while let Some(cmd) = first_cmd.take().or_else(|| rx.try_recv()) {
                match apply_command(&mut overlay, kind, cmd) {
                    ControlFlow::Continue(render) => needs_render |= render,
                    ControlFlow::Break(()) => return,
                }
            }

            if !overlay.poll_events() {
                break;
            }

            if let Some(ref tx) = registry_action_tx {
                for action in overlay.take_pending_registry_actions() {
                    let _ = tx.send(action);
                }
            }

            for step in overlay.take_pending_steps() {
                super::steps::send(kind, step);
            }

            if overlay.needs_render() | overlay.frame_mut().take_stepper_dirty() {
                needs_render = true;
            }

            if overlay.frame().window().pending_size().is_some() {
                needs_render = true;
            }

            // Position is saved on lock, not continuously
            let _ = overlay.take_position_dirty();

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
    let (tx, mut rx) = mailbox::<OverlayCommand>(kind.config_key(), 32);

    let (confirm_tx, confirm_rx) = std::sync::mpsc::channel::<Result<(), String>>();

    let handle = thread::spawn(move || {
        // SendPtr since the overlay can't move between threads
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

        let mut first_cmd = rx.blocking_recv();
        let mut needs_render = true;
        let mut was_in_resize_corner = false;
        let mut was_resizing = false;

        loop {
            while let Some(cmd) = first_cmd.take().or_else(|| rx.try_recv()) {
                let flow = dispatch::Queue::main().exec_sync(move || {
                    // SAFETY: overlay_ptr is valid and we're on main thread
                    let overlay = unsafe { &mut *overlay_ptr.get() };
                    apply_command(overlay, kind, cmd)
                });
                match flow {
                    ControlFlow::Continue(render) => needs_render |= render,
                    ControlFlow::Break(()) => {
                        dispatch::Queue::main().exec_sync(move || {
                            let _ = unsafe { Box::from_raw(overlay_ptr.get()) };
                        });
                        return;
                    }
                }
            }

            let should_continue = dispatch::Queue::main().exec_sync(move || {
                let overlay = unsafe { &mut *overlay_ptr.get() };
                overlay.poll_events()
            });

            if !should_continue {
                break;
            }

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

            let overlay_needs_render = dispatch::Queue::main().exec_sync(move || {
                let overlay = unsafe { &mut *overlay_ptr.get() };
                overlay.needs_render() | overlay.frame_mut().take_stepper_dirty()
            });
            if overlay_needs_render {
                needs_render = true;
            }

            let has_pending_size = dispatch::Queue::main().exec_sync(move || {
                let overlay = unsafe { &*overlay_ptr.get() };
                overlay.frame().window().pending_size().is_some()
            });
            if has_pending_size {
                needs_render = true;
            }

            dispatch::Queue::main().exec_sync(move || {
                let overlay = unsafe { &mut *overlay_ptr.get() };
                let _ = overlay.take_position_dirty();
            });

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

            let sleep_ms = if is_interactive { 16 } else { locked_sleep_ms(kind) };
            thread::sleep(std::time::Duration::from_millis(sleep_ms));
        }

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

/// Relative to its monitor: layer-shell margins on Wayland, converted to absolute on Windows.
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

fn start<O: Overlay>(
    kind: OverlayType,
    registry_action_tx: Option<std::sync::mpsc::Sender<RaidRegistryAction>>,
    create: impl FnOnce() -> Result<O, PlatformError> + Send + 'static,
) -> PendingOverlay {
    let factory = move || create().map_err(|e| format!("Failed to create {} overlay: {e}", kind.label()));
    spawn_overlay_with_factory(factory, kind, registry_action_tx)
}

/// Built inside that thread, so each arm moves the settings its constructor takes into a closure.
pub fn spawn_overlay(kind: OverlayType, settings: &OverlaySettings) -> PendingOverlay {
    use baras_overlay::OverlayConfigUpdate as C;

    let window = window_config(kind, &settings.get_position(kind.config_key()));
    let title = match kind {
        OverlayType::Metric(metric) => metric.title(),
        _ => kind.label(),
    };

    match OverlayManager::create_config_update(kind, settings, false) {
        C::Metric(appearance, show_empty_bars, stack_from_bottom, class_icon_mode, _, _) => {
            start(kind, None, move || {
                MetricOverlay::new(
                    window,
                    title,
                    appearance,
                    show_empty_bars,
                    stack_from_bottom,
                    class_icon_mode,
                )
            })
        }
        C::Personal(config, _) => start(kind, None, move || PersonalOverlay::new(window, config)),
        C::Raid(config, _, _) => {
            let (registry_tx, registry_rx) = std::sync::mpsc::channel();
            let window = OverlayConfig {
                snap_to_grid: false,
                ..window
            };
            let mut overlay = start(kind, Some(registry_tx), move || RaidOverlay::new(window, config));
            overlay.handle.registry_action_rx = Some(registry_rx);
            overlay
        }
        C::BossHealth(config, _) => start(kind, None, move || BossHealthOverlay::new(window, config)),
        C::TimersA(config, _) | C::TimersB(config, _) => {
            start(kind, None, move || TimerOverlay::new(window, config, title))
        }
        C::Challenge(config, ..) => start(kind, None, move || ChallengeOverlay::new(window, config)),
        C::Alerts(config, _) => start(kind, None, move || AlertsOverlay::new(window, config)),
        C::EffectsA(config, _) | C::EffectsB(config, _) | C::EffectsC(config, _) => {
            start(kind, None, move || EffectsOverlay::new(window, config, title))
        }
        C::Cooldowns(config, _) | C::CooldownsB(config, _) => {
            start(kind, None, move || CooldownOverlay::new(window, config))
        }
        C::DotTracker(config, _) => start(kind, None, move || DotTrackerOverlay::new(window, config)),
        C::Notes(config, _) => start(kind, None, move || NotesOverlay::new(window, config)),
        C::CombatTime(config, _) => start(kind, None, move || CombatTimeOverlay::new(window, config)),
        C::AbilityCast(config) => start(kind, None, move || AbilityCastOverlay::new(window, config)),
        C::PvpScorecard(config, _) => start(kind, None, move || PvpScorecardOverlay::new(window, config)),
        C::BossPriority(config) => start(kind, None, move || BossPriorityOverlay::new(window, config)),
        C::OperationTimer(config) => start(kind, None, move || OperationTimerOverlay::new(window, config)),
        C::EnemyFrames(config, class_colors, _) => start(kind, None, move || {
            EnemyFramesOverlay::new(window, config, class_colors)
        }),
    }
}
