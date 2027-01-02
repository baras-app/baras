---
name: baras
description: "BARAS maintenance, architecture questions and repository audits."
version: 1.1.0
author: Hermes Agent (baras-helper)
license: MIT
---

# BARAS maintenance

See [project guidance](../../../AGENTS.md) and [the contributor guide](../../../docs/CONTRIBUTING.md).
Use the checkout's manifests, workflows and `just --list` for current dependencies, targets and commands.

## Choosing a workflow

- [Log analysis](../baras-cli/SKILL.md) for CLI output, definitions and replay.
- [Verification](../baras-gates/SKILL.md) for code and UI changes.
- [Repository triage](../baras-triage/SKILL.md) for CI, PRs and branch health.
- [Release preparation](../draft-release/SKILL.md) for notes, versioning and preflight.

## Investigations

When comparing architectures, account for shipping platforms, existing integrations, migration cost
and the public contracts of the CLI, engine and definitions. Measure performance claims on comparable workloads.

- [Build time and editor memory](references/build-perf-triage.md)
- [Tool usage](references/dead-tooling-sweep.md)
- [Documentation claims](references/doc-claims-audit.md)
- [UI copy](references/ui-copy-audit.md)
- [Where to verify facts](references/corpus-map.md)

Keep private tooling and research local. When a commit is requested, follow the surrounding commit
style and keep unrelated work separate.
