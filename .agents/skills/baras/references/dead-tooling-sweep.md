# Tool usage review

Inventory scripts, generated data and recipes separately. Check imports, shell calls, workflow files,
documentation, active local skills and manual entry points. Trace dependencies between scripts.
An ignored file can still be in use. Historical mentions and cached bytecode are weak evidence.

Report confirmed callers, likely obsolete pairs and uncertain ownership. A review alone leaves files
intact. For requested removals, preserve recoverable copies of untracked work, check dependent recipes
and verify `just --list` and the affected workflow.
