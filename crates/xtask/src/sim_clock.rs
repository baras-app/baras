//! A clock the program sets itself. The session, timers and effects read `Instant::now()` deep inside core, so the
//! C library's `clock_gettime`, which std and chrono call, is replaced for this whole program.
//! Until `start` it gives the real time.

#[cfg(target_os = "linux")]
use std::sync::OnceLock;
#[cfg(target_os = "linux")]
use std::sync::atomic::{AtomicU64, Ordering};

use baras_engine::GameTime;

/// 0 = the real clock
#[cfg(target_os = "linux")]
static MONOTONIC_NS: AtomicU64 = AtomicU64::new(0);
#[cfg(target_os = "linux")]
static REALTIME_NS: AtomicU64 = AtomicU64::new(0);
#[cfg(target_os = "linux")]
static STARTED: OnceLock<(u64, GameTime)> = OnceLock::new();

/// The kernel ends waits by its own monotonic clock: one that ran behind it would end every wait at once
#[cfg(target_os = "linux")]
const LEAD_NS: u64 = 3_600_000_000_000;

#[cfg(target_os = "linux")]
fn kernel_gettime(clock: libc::clockid_t, out: *mut libc::timespec) -> libc::c_int {
    // SAFETY: the kernel checks the pointer itself and answers a bad one with an error
    unsafe { libc::syscall(libc::SYS_clock_gettime, clock, out) as libc::c_int }
}

/// # Safety
/// `out` must be valid for a write, as for the C function.
#[cfg(target_os = "linux")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn clock_gettime(clock: libc::clockid_t, out: *mut libc::timespec) -> libc::c_int {
    let monotonic = MONOTONIC_NS.load(Ordering::SeqCst);
    if monotonic == 0 {
        return kernel_gettime(clock, out);
    }
    let ns = match clock {
        libc::CLOCK_MONOTONIC | libc::CLOCK_MONOTONIC_RAW | libc::CLOCK_MONOTONIC_COARSE | libc::CLOCK_BOOTTIME => {
            monotonic
        }
        libc::CLOCK_REALTIME | libc::CLOCK_REALTIME_COARSE => REALTIME_NS.load(Ordering::SeqCst),
        _ => return kernel_gettime(clock, out),
    };
    let time = libc::timespec {
        tv_sec: (ns / 1_000_000_000) as libc::time_t,
        tv_nsec: (ns % 1_000_000_000) as libc::c_long,
    };
    // SAFETY: the caller passes a pointer it may write to
    unsafe { out.write(time) };
    0
}

/// Both clocks stand at `at` until `set`. The local zone must be UTC, so that `Local::now()` is the game's time.
#[cfg(target_os = "linux")]
pub fn start(at: GameTime) -> Result<(), String> {
    use std::time::{Duration, Instant};

    let mut real = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    if kernel_gettime(libc::CLOCK_MONOTONIC, &mut real) != 0 {
        return Err("no monotonic clock".into());
    }
    let base = real.tv_sec as u64 * 1_000_000_000 + real.tv_nsec as u64 + LEAD_NS;
    if STARTED.set((base, at)).is_err() {
        return Err("the simulated clock is already running".into());
    }
    set(at);

    let before = Instant::now();
    MONOTONIC_NS.fetch_add(1_000_000, Ordering::SeqCst);
    let moved = Instant::now() - before;
    MONOTONIC_NS.fetch_sub(1_000_000, Ordering::SeqCst);
    if moved != Duration::from_millis(1) || chrono::Local::now().naive_local() != at.naive() {
        return Err("the simulated clock does not reach std or chrono in this build".into());
    }
    Ok(())
}

#[cfg(not(target_os = "linux"))]
pub fn start(_: GameTime) -> Result<(), String> {
    Err("time can only be simulated on Linux".into())
}
/// Never moves back
#[cfg(target_os = "linux")]
pub fn set(at: GameTime) {
    let Some((base, started)) = STARTED.get() else {
        return;
    };
    let since = (at - *started).num_nanoseconds().unwrap_or(0).max(0) as u64;
    MONOTONIC_NS.fetch_max(base + since, Ordering::SeqCst);
    let realtime = at.naive().and_utc().timestamp_nanos_opt().unwrap_or(0).max(0) as u64;
    REALTIME_NS.fetch_max(realtime, Ordering::SeqCst);
}
