/// Unbounded, rten takes every physical core and each thread's arena keeps its share of the peak.
/// Eight stays within about 50 ms of the unbounded pass.
const MAX_RTEN_THREADS: usize = 8;

/// rten reads `RTEN_NUM_THREADS` once, at pool creation; ocrs exposes no other way. An existing value wins.
///
/// # Safety
///
/// Must run before any other thread starts: setting an environment variable races with readers.
pub unsafe fn configure_threads() {
    const VAR: &str = "RTEN_NUM_THREADS";
    if std::env::var_os(VAR).is_some() {
        return;
    }
    let threads = num_cpus::get_physical().clamp(1, MAX_RTEN_THREADS);
    // SAFETY: the caller promises no other thread is running yet.
    unsafe { std::env::set_var(VAR, threads.to_string()) };
}

/// glibc keeps each rten thread's freed activation tensors in its own arena, leaving the process
/// hundreds of MB above where it started. Windows and macOS release large blocks on their own; musl has no such call.
pub fn release_memory() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: malloc_trim only walks the allocator's own free lists.
    unsafe {
        libc::malloc_trim(0);
    }
}
