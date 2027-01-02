---
name: baras-cli
description: "Analyze SWTOR logs and verify definitions using the public BARAS CLI."
version: 1.0.0
author: Hermes Agent (baras-helper)
license: MIT
---

# Combat log analysis

See [the CLI reference](../../../docs/format.md) for installation, options and field names.
From the repository root, `just cli` uses the checkout's definitions. Choose a fresh output directory
because parse replaces its own output files. Keep logs and generated data private.

```sh
just cli fights "$log"
just cli parse "$log" --out "$out" --with events,fights,signals
jq '.fights[] | {fight_id, name, result, duration_ms, parquet_file}' "$out/summary.json"
```

Use the reported fight ID for replay. Read the corresponding Parquet file relative to the output
directory for per-target and ability breakdowns. Use `signals.ndjson` for timelines. For comparisons,
match difficulty, result, time window and player attribution. Inspect raw lines for parsing issues.
If the engine output cannot establish a number, describe the gap.

## Definitions and replay

Check [the DSL](../../../docs/dsl.md) for supported fields. Validate each changed definition and
inspect the relevant timer or effect output on a representative pull.

```sh
just cli check "$definition"
just cli timers "$log" --fight "$fight_id"
just cli effects "$log" --fight "$fight_id"
```

For live consumers, `just cli live --replay "$log"` emits the event stream.
