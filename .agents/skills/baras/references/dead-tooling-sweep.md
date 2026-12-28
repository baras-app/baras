# Pruning scripts/ and justfile recipes

`scripts/` is gitignored: no git history to restore from, and generated junk accumulates there until
someone sweeps it. `tools/css/` and `scripts/ui-check/` back real gates, so "gitignored" is not "dead".

## Procedure

1. **Snapshot first.** `tar czf <workspace>/snapshots/scripts-snapshot-$(date +%Y%m%d).tar.gz -C ~/baras scripts`.
   Never delete untracked files without it. Keep the tarball outside the repo.
2. **Inventory by weight, not by count.** Per top-level entry: file count and MB. Thousands of files in
   a "tool" directory means generated data (icons, converted TOML, screenshots, `__pycache__`).
3. **Build the usage matrix against the LIVE corpus only:** `justfile`, `.github/workflows/*.yml`,
   tracked `docs/*.md`, `.agents/skills/**`, `crates/**/*.rs`, `app/**/*.rs`, `README.md`.
   Hits from `.claude/`, `.remember/`, `.superpowers/`, `docs/superpowers/` are historical notes, not usage.
4. **Classify:** LIVE (in the live corpus) / helper (imported or invoked by another tool — check
   `import` and `from` in remaining scripts first) / one-shot (converter or extractor whose output is
   already committed under `definitions/`) / dead.
5. **Delete** generated data and one-shot converters; **keep** live tools. Research tooling
   (`boss_*`, `bar_*`, `model_*`, `boss_sheets/`) belongs to the user's side of the fence — report it,
   never delete it unasked.
6. **Justfile:** a recipe is dead only when nothing outside its own body calls it AND its script is
   gone. Helper recipes are referenced as variables (`{{dev_config}}`), not `just <name>`; entry points
   (`dev`, `check`, `lint`, `test`) are legitimately unreferenced. After editing, `just --list` must
   parse, then `git diff --stat` and commit.
7. **Delete script and recipe together.** A recipe calling a deleted script is a broken build step.

## Pitfalls

- A bare filename search matches asset paths. `app/src/**` references `/assets/icons/...`; that is not
  `scripts/icons/`. Confirm the full relative path before calling anything live.
- `__pycache__/*.pyc` names show where a script used to live (`tools/css/` was once `scripts/`). Trust
  the live `.py` location, not the cache.
- A script referenced only by the recipe you are deleting is dead as a pair, not "live".
- Report the delta: files and MB before/after plus the per-bucket list. "Cleaned up" without numbers
  is not a result.
