# Build time and editor memory

Separate cold builds, incremental checks, linking and editor memory. Record the toolchain, target,
profile, cache state and workload. Compare the same workload before and after a change.

- Use `cargo check -p baras-analysis` for a scoped native check. Compare with the affected package.
- Use `cargo build --timings` for build costs. Measure linking separately before changing linkers.
- Inspect rust-analyzer processes, enabled targets, macro expansion and check-on-save settings.
  Compare peak memory during an edit with idle usage.
- Use tracked files for source counts. Account for build outputs and additional worktrees separately
  when measuring disk usage.

Evaluate linker availability, cache compatibility with incremental compilation and release runtime
tradeoffs before recommending configuration changes. Keep cleanup separate from measurement.
