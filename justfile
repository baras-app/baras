default:
  @just --list

# Development copies keep their config, history and caches here, apart from the installed app's
dev_config := env("BARAS_DEV_CONFIG_DIR", config_directory() / "baras-dev")

# A checkout of the maps repository: dev builds read replay maps from it instead of downloading (set it empty to download)
maps_repo := env("BARAS_MAPS_DIR", justfile_directory() / ".." / "baras-maps")

# The parse worker is bundled only by release builds (tauri.release.conf.json); dev runs target/debug's,
# rebuilt and build-id checked by the app before each use
tauri_dev := "cargo tauri dev"

# Run the app with hot-reload against the dev config directory (the app finds the parse-worker next to its own exe in target/debug)
# Flags after `dev` go to the app: `just dev --review-tips` pages through every tip of the day
dev *app_args:
  cargo build -p baras-parse-worker && \
  cd app && BARAS_CONFIG_DIR="{{dev_config}}" BARAS_MAPS_DIR="{{maps_repo}}" DEBUG_LOGGING=1 {{tauri_dev}} {{ if app_args == "" { "" } else { "-- -- " + app_args } }} 2>&1 | tee /tmp/baras.log

# Same as `dev`, in a 1280x650 window: what a 1080p monitor at 150% display scaling gives the app (docs/ui-sizing.md)
dev-small:
  cargo build -p baras-parse-worker && \
  cd app && BARAS_CONFIG_DIR="{{dev_config}}" BARAS_MAPS_DIR="{{maps_repo}}" BARAS_SKIP_WINDOW_STATE=1 DEBUG_LOGGING=1 \
    cargo tauri dev --config '{"app":{"windows":[{"title":"BARAS (1280x650)","width":1280,"height":650,"minWidth":960,"minHeight":600}]}}' 2>&1 | tee /tmp/baras.log

# Same as `dev`, but on the installed app's own config directory
dev-live:
  cargo build -p baras-parse-worker && \
  cd app && BARAS_MAPS_DIR="{{maps_repo}}" DEBUG_LOGGING=1 {{tauri_dev}} 2>&1 | tee /tmp/baras.log

# Copy the installed app's settings, definitions and characters into the dev config directory (not its history, parsed data or logs)
dev-seed:
  #!/usr/bin/env bash
  set -euo pipefail
  src="{{config_directory()}}/baras"
  mkdir -p "{{dev_config}}"
  for item in config.toml profiles characters.json library.json timer_preferences.toml definitions sounds models; do
    [[ -e "$src/$item" ]] && cp -r "$src/$item" "{{dev_config}}/"
  done
  # Dev builds share the game's log folder: auto-archive there would move logs into the dev archive
  [[ -e "{{dev_config}}/config.toml" ]] && sed -i '/^archive_after_days *=/d' "{{dev_config}}/config.toml"
  echo "✓ Seeded {{dev_config}} from $src"

# Type-check the backend and the WASM frontend
check: css-check
  cargo check -p app
  cd app && cargo check --target wasm32-unknown-unknown

# Regenerate the palette themes in app/assets/themes from scripts/gen_themes.py
gen-themes:
  python3 scripts/gen_themes.py

# Fail on a CSS class name claimed by more than one feature (the stylesheets are one namespace), on sizing that breaks small windows (docs/ui-sizing.md), and on raw colors or new base-family classes (docs/ui-patterns.md)
css-check:
  python3 tools/css/check_css_classes.py
  python3 tools/css/check_css_sizing.py
  python3 tools/css/check_css_patterns.py
  python3 tools/css/tests/test_check_css_sizing.py

# Render every page at small window sizes in headless Chromium and fail on clipped, off-screen or unreadable content (needs `just dev` running; args: --only ID, --sizes WxH, --selftest)
ui-check *args:
  node scripts/ui-check/run.mjs --selftest
  node scripts/ui-check/run.mjs {{args}}

# Where `ui-record` keeps its own config and its one log, apart from every other config directory
ui_record_dir := justfile_directory() / "target" / "ui-check"

# Prepare an isolated config whose log folder holds exactly one log with data (env: UI_CHECK_LOG, default: the largest in test-log-files/)
ui-record-setup:
  #!/usr/bin/env bash
  set -euo pipefail
  log="${UI_CHECK_LOG:-$(ls -S test-log-files/combat_*.txt 2>/dev/null | head -1)}"
  if [[ -z "$log" || ! -s "$log" ]]; then
    echo "ui-record: no log with data to use; set UI_CHECK_LOG=/path/to/combat_....txt or put one in test-log-files/" >&2
    exit 1
  fi
  mkdir -p "{{ui_record_dir}}/logs" "{{ui_record_dir}}/config"
  find "{{ui_record_dir}}/logs" -maxdepth 1 -type f -delete
  cp "$log" "{{ui_record_dir}}/logs/"
  config="{{ui_record_dir}}/config/config.toml"
  if [[ -f "{{dev_config}}/config.toml" ]]; then
    grep -v '^log_directory *=' "{{dev_config}}/config.toml" > "$config.rest" || true
  else
    : > "$config.rest"
  fi
  { echo "log_directory = \"{{ui_record_dir}}/logs\""; cat "$config.rest"; } > "$config"
  rm "$config.rest"
  echo "✓ ui-record will parse $(basename "$log") ($(du -h "$log" | cut -f1)) from {{ui_record_dir}}/logs"

# Record ui-check's fixture: run the dev app on that config, where it parses the log, walks every page by itself and saves scripts/ui-check/fixtures/raid.json. Stop `just dev` first; don't click while it runs.
ui-record: ui-record-setup
  #!/usr/bin/env bash
  set -euo pipefail
  cargo build -p baras-parse-worker
  node scripts/ui-check/record-server.mjs "{{ui_record_dir}}/inject.js" &
  server=$!
  trap 'kill $server 2>/dev/null || true' EXIT
  cd app
  BARAS_CONFIG_DIR="{{ui_record_dir}}/config" BARAS_MAPS_DIR="{{maps_repo}}" BARAS_UI_RECORD_SCRIPT="{{ui_record_dir}}/inject.js" \
    BARAS_SKIP_WINDOW_STATE=1 DEBUG_LOGGING=1 {{tauri_dev}} 2>&1 | tee /tmp/baras.log

# Everything the Check workflow gates on: formatting, clippy with warnings as errors, and tests
lint: css-check
  cargo fmt --all --check
  cargo clippy --workspace --exclude app-ui --all-targets -- -D warnings
  cd app && cargo clippy --target wasm32-unknown-unknown -- -D warnings

# Same tests the Check workflow runs on pull requests
test:
  cargo test --locked --workspace --exclude app-ui

# Advisories, licenses, sources and duplicate versions, as CI runs them (needs cargo-deny)
deny:
  cargo deny check

# Create and drop an overlay N times and print memory growth (catches teardown leaks)
soak cycles="200":
  cargo run --release -q -p baras-overlay --example soak -- {{cycles}}

# Delete build artifacts not touched in the last two weeks (target/ grows without bound otherwise)
sweep:
  cargo sweep --time 14

# Build parse-worker and copy to binaries dir with platform-specific name
build-parse-worker:
  #!/usr/bin/env bash
  set -euo pipefail
  cargo build --release -p baras-parse-worker
  TARGET=$(rustc -vV | grep host | cut -d' ' -f2)
  mkdir -p app/src-tauri/binaries
  EXE=""; [[ "$TARGET" == *windows* ]] && EXE=".exe"
  cp "target/release/baras-parse-worker${EXE}" \
     "app/src-tauri/binaries/baras-parse-worker-${TARGET}${EXE}"
  echo "✓ parse-worker binary updated for ${TARGET}"

# Build AppImage/deb (NO_STRIP needed on Arch due to linuxdeploy incompatibility)
bundle: build-parse-worker
  cd app && NO_STRIP=1 cargo tauri build --config "$PWD/src-tauri/tauri.release.conf.json"

# Build release binary only (no bundle)
build-app:
  cd app && cargo tauri build --no-bundle --config "$PWD/src-tauri/tauri.release.conf.json"

# Run the newest AppImage `just bundle` produced, passing any args through
run-app-image *args:
  #!/usr/bin/env bash
  set -euo pipefail
  img=$(ls -t "{{justfile_directory()}}"/target/release/bundle/appimage/*.AppImage 2>/dev/null | head -n 1 || true)
  [[ -n "$img" ]] || { echo "No AppImage found: run 'just bundle' first"; exit 1; }
  echo "▶ ${img##*/}"
  exec "$img" {{args}}

# Record effect-tracker timelines for every test log as the baseline for `just effects-diff`
effects-golden defs="definitions":
  just _effects-timelines golden {{defs}}

# Replay every test log and diff the effect-tracker timelines against `just effects-golden`
effects-diff defs="definitions":
  #!/usr/bin/env bash
  set -euo pipefail
  just _effects-timelines current {{defs}}
  tag=$(basename {{defs}})
  diff -r target/effects-timeline/golden/$tag target/effects-timeline/current/$tag && echo "✓ timelines identical"

_effects-timelines kind defs:
  #!/usr/bin/env bash
  set -euo pipefail
  cargo build -q --release -p baras-validate
  out=target/effects-timeline/{{kind}}/$(basename {{defs}})
  rm -rf "$out" && mkdir -p "$out"
  find test-log-files -name '*.txt' -print0 | xargs -0 -P "$(nproc)" -I{} sh -c \
    'n=$(echo "{}" | sed "s|^test-log-files/||; s|/|__|g"); target/release/baras-validate -l "{}" -d "{{defs}}" --effects-timeline "'"$out"'/$n" 2>"'"$out"'/$n.coverage" </dev/null'
  echo "✓ $(ls "$out" | grep -vc coverage) timelines in $out"

# Rebuild definitions/encounters/timer_history.json (every shipped version of each boss timer, all tags)
timer-history:
  cargo run -q -p baras-validate --bin timer_history

# ─────────────────────────────────────────────────────────────────────────
# Releasing
# ─────────────────────────────────────────────────────────────────────────

# Start the next version: bump tauri.conf.json to today's date and open its changelogs/ file
new-version:
  #!/usr/bin/env bash
  set -euo pipefail
  CONF=app/src-tauri/tauri.conf.json
  OLD=$(jq -r '.version' "$CONF")
  NEW=$(date +%Y.%-m.%-d)
  [[ "$OLD" != "$NEW" ]] || { echo "Version is already $NEW"; exit 1; }
  [[ ! -e "changelogs/v$NEW.md" ]] || { echo "changelogs/v$NEW.md already exists"; exit 1; }
  printf '# v%s\n\n' "$NEW" > "changelogs/v$NEW.md"
  sed -i "s|\"version\": \"$OLD\"|\"version\": \"$NEW\"|" "$CONF"
  just timer-history
  echo "✓ $OLD → $NEW; write the notes in changelogs/v$NEW.md"

# Publish the version in tauri.conf.json from master via the Build workflow
release:
  #!/usr/bin/env bash
  set -euo pipefail
  VERSION=$(jq -r '.version' app/src-tauri/tauri.conf.json)
  [[ "$(git branch --show-current)" == master ]] || { echo "Releases are cut from master"; exit 1; }
  [[ -z "$(git status --porcelain)" ]] || { echo "Working tree is not clean"; exit 1; }
  git fetch -q origin master
  [[ "$(git rev-parse HEAD)" == "$(git rev-parse origin/master)" ]] || { echo "master differs from origin/master"; exit 1; }
  [[ "$(head -n 1 "changelogs/v$VERSION.md" 2> /dev/null)" == "# v$VERSION" ]] || { echo "changelogs/v$VERSION.md is missing or does not start with '# v$VERSION'"; exit 1; }
  gh workflow run build.yml --ref master -f release=true
  echo "✓ Release v$VERSION started; follow it with: gh run watch"

# List site pages to review since the last release (report only; site repo: BARAS_SITE_DIR or ../baras-app.github.io)
site-check *since:
  python3 scripts/site_check.py check {{since}}

# Copy changelogs/ into the site repo (no commit)
site-changelogs:
  python3 scripts/site_check.py changelogs

# Run the Check workflow on the current branch including the macOS lint job, which pushes skip (pre-release)
ci-platform:
  gh workflow run check.yml --ref "$(git branch --show-current)"

# Build the current branch in CI without releasing (args pass to gh, e.g. -f build_macos=false)
ci-build *args:
  gh workflow run build.yml --ref "$(git branch --show-current)" {{args}}

# Sync encounter definitions to build output (for dev without full rebuild)
sync-defs:
  #!/usr/bin/env bash
  set -euo pipefail
  DEST="target/debug/definitions/encounters"
  mkdir -p "$DEST"
  find definitions/encounters -name '*.toml' -exec cp -t "$DEST" {} +
  echo "✓ Synced $(ls "$DEST"/*.toml | wc -l) encounter definitions"

# Extract every operation's and PvP zone's replay maps (images + world bounds) from the game client into the maps repository checkout (env: BARAS_MAPS_DIR, SWTOR_EXTRACTOR, SWTOR_ASSETS; needs ImageMagick)
extract-maps:
  #!/usr/bin/env bash
  set -euo pipefail
  EXTRACTOR="${SWTOR_EXTRACTOR:-$HOME/dedicatedabilitydataswtorsextractor}"
  ASSETS="${SWTOR_ASSETS:-$HOME/.local/share/Steam/steamapps/common/Star Wars - The Old Republic/Assets}"
  PY="$EXTRACTOR/.venv/bin/python"
  [[ -x "$PY" ]] || { echo "No venv at $EXTRACTOR/.venv (python -m venv .venv && .venv/bin/pip install zstandard)"; exit 1; }
  [[ -d "$ASSETS" ]] || { echo "Assets folder not found: $ASSETS"; exit 1; }
  command -v magick >/dev/null || { echo "ImageMagick (magick) not found"; exit 1; }
  [[ -f "{{maps_repo}}/extract_maps.py" ]] || { echo "No maps repository checkout at {{maps_repo}} (git clone git@github.com:baras-app/baras-maps.git)"; exit 1; }
  "$PY" "{{maps_repo}}/extract_maps.py" --assets "$ASSETS" --extractor "$EXTRACTOR" \
    --encounters "{{justfile_directory()}}/definitions/encounters/operations" \
    --areas "{{justfile_directory()}}/assets/game-data/pvp_areas.csv"

# Bake the map pages each boss is fought on into the operation definitions, from the logs in test-log-files/operations (env: BARAS_MAPS_DIR)
bake-boss-maps:
  cargo build -q --release -p baras-validate
  python3 scripts/bake_boss_map_pages.py --validate target/release/baras-validate --index "{{maps_repo}}/pages.v2.toml" \
    --encounters definitions/encounters/operations --logs test-log-files/operations

# Run the SWTOR ability extractor and copy ability_data.csv, effect_data.csv + npc_radius.csv into assets/game-data (env: SWTOR_EXTRACTOR, SWTOR_ASSETS; args pass to main.py, e.g. --no-npc)
extract-abilities *args:
  #!/usr/bin/env bash
  set -euo pipefail
  EXTRACTOR="${SWTOR_EXTRACTOR:-$HOME/dedicatedabilitydataswtorsextractor}"
  ASSETS="${SWTOR_ASSETS:-$HOME/.local/share/Steam/steamapps/common/Star Wars - The Old Republic/Assets}"
  PY="$EXTRACTOR/.venv/bin/python"
  [[ -x "$PY" ]] || { echo "No venv at $EXTRACTOR/.venv (python -m venv .venv && .venv/bin/pip install zstandard)"; exit 1; }
  [[ -d "$ASSETS" ]] || { echo "Assets folder not found: $ASSETS"; exit 1; }
  (cd "$EXTRACTOR" && "$PY" main.py --assets "$ASSETS" {{args}})
  for f in ability_data effect_data npc_radius; do
    [[ -f "$EXTRACTOR/data/extracted/$f.csv" ]] || continue  # npc_radius is skipped by --no-npc
    cp "$EXTRACTOR/data/extracted/$f.csv" "{{justfile_directory()}}/assets/game-data/$f.csv"
    echo "✓ assets/game-data/$f.csv updated ($(($(wc -l < "{{justfile_directory()}}/assets/game-data/$f.csv") - 1)) rows)"
  done

# Sync bundled definitions with Parsely's metadata snapshot (assets/game-data/parsely_metadata.json): --fetch refreshes it, --slugs / --boss-damage pick what to sync, --write applies
parsely-sync *args:
  python3 -I scripts/parsely_sync.py {{args}}

# Regenerate the shipped effect catalogue from extractor output (env: SWTOR_EXTRACTOR; e.g. --data-version 2026.12.07.2, or --check to only see what changes)
catalogue-gen *args:
  python3 tools/catalogue/update.py --extractor "${SWTOR_EXTRACTOR:-$HOME/dedicatedabilitydataswtorsextractor}" {{args}}

# Compare the generated catalogue with combat logs (run catalogue-gen first; args: log folder or files, --out FILE, --disc NAME)
catalogue-evidence *args:
  python3 tools/catalogue/log_evidence.py --discipline-ids assets/game-data/discipline_ids.csv {{args}}
