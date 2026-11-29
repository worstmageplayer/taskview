# Project instructions

Linux desktop calendar in Rust (`egui`/`eframe`).

- `docs/PLAN.md`: product behaviour
- `docs/DESIGN.md`: interface spec and shared component owners
- `docs/WORKFLOW.md`: multi-agent middleman workflow and execution protocol
- `README.md`: launch and everyday usage

## Decisions and protected files

- Read `docs/WORKFLOW.md` before starting work and strictly obey its `Git Action` gate and zero-retry Failure Report protocol.

- Confirm new or changed product behaviour, material assumptions, and requirement conflicts with the user before implementing; continue independent authorised work while waiting.
- Do not edit `AGENTS.md` or `docs/PLAN.md` without explicit approval (general task permission does not include them; explain the proposed change first).
- After any approved edit to `docs/PLAN.md`, name the affected sections and summarize each change in the final response.

## Implementation

- Keep changes small and focused; avoid speculative features, unnecessary abstractions, or unapproved stack/dependency changes.
- Follow `docs/DESIGN.md`: honour the single-signal rule, make shared UI changes in the owning component family (passing view variations as inputs), and verify all affected views.
- Keep local JSON storage only (no sync, migration, backups, or exports); reject unsupported formats without overwriting them.
- Avoid repeated full-data scans, unbounded rendering, and blocking disk I/O in interaction paths; measure representative workloads before claiming performance gains.
- Verify task, recurrence, persistence, and interaction behaviour with focused tests, performance checks, and desktop validation.
