//! The monitor list. Read on the main thread, then kept current by AppKit's notification, so overlay
//! threads can ask for it without waiting for main.

use std::ptr::NonNull;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use block2::RcBlock;
use dispatch2::run_on_main;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplicationDidChangeScreenParametersNotification, NSScreen};
use objc2_foundation::{NSNotification, NSNotificationCenter};

use crate::platform::MonitorInfo;

static MONITORS: Mutex<Option<Vec<MonitorInfo>>> = Mutex::new(None);
static GENERATION: AtomicU64 = AtomicU64::new(0);

/// The menu-bar screen comes first: global coordinates start at its top left
pub fn get_all_monitors() -> Vec<MonitorInfo> {
    let known = MONITORS.lock().unwrap_or_else(|p| p.into_inner()).clone();
    known.unwrap_or_else(|| run_on_main(watch))
}

/// Goes up whenever the monitors change
pub(super) fn generation() -> u64 {
    GENERATION.load(Ordering::Acquire)
}

fn watch(mtm: MainThreadMarker) -> Vec<MonitorInfo> {
    if let Some(known) = &*MONITORS.lock().unwrap_or_else(|p| p.into_inner()) {
        return known.clone();
    }
    let on_change = RcBlock::new(|_: NonNull<NSNotification>| {
        if let Some(mtm) = MainThreadMarker::new() {
            refresh(mtm);
        }
    });
    // SAFETY: the block takes the one argument the center passes and captures nothing. The center keeps it.
    let _observer = unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(NSApplicationDidChangeScreenParametersNotification),
            None,
            None,
            &on_change,
        )
    };
    refresh(mtm)
}

fn refresh(mtm: MainThreadMarker) -> Vec<MonitorInfo> {
    let monitors = read(mtm);
    let mut known = MONITORS.lock().unwrap_or_else(|p| p.into_inner());
    // The notification also comes for changes that move no monitor, like the Dock's
    if known.as_ref() != Some(&monitors) {
        *known = Some(monitors.clone());
        GENERATION.fetch_add(1, Ordering::Release);
    }
    monitors
}

fn read(mtm: MainThreadMarker) -> Vec<MonitorInfo> {
    // Not `mainScreen`, which follows focus
    let screens = NSScreen::screens(mtm);
    let Some(origin_height) = screens.iter().next().map(|s| s.frame().size.height) else {
        return Vec::new();
    };

    let names: Vec<String> = screens.iter().map(|s| s.localizedName().to_string()).collect();
    screens
        .iter()
        .zip(names.iter())
        .enumerate()
        .map(|(i, (screen, name))| {
            let frame = screen.frame();
            // Names survive reordering; the index only separates identical displays
            let id = if names.iter().filter(|n| *n == name).count() > 1 {
                format!("{name} ({i})")
            } else {
                name.clone()
            };

            MonitorInfo {
                id,
                name: name.clone(),
                x: frame.origin.x as i32,
                y: (origin_height - frame.origin.y - frame.size.height) as i32,
                width: frame.size.width as u32,
                height: frame.size.height as u32,
                is_primary: i == 0,
            }
        })
        .collect()
}
