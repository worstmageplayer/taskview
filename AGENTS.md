# Project instructions

Linux desktop calendar in Rust (`egui`/`eframe`).

- `docs/PLAN.md`: product behaviour
- `docs/DESIGN.md`: interface spec and shared component owners
- `docs/TESTING.md`: test layout, shared harnesses, and naming conventions
- `docs/WORKFLOW.md`: multi-agent middleman workflow and execution protocol
- `README.md`: launch and everyday usage

## Decisions and protected files

- Read and follow `docs/WORKFLOW.md` **only** when the prompt explicitly opts in (`Workflow: Multi-Agent Middleman`), strictly obeying its `Git Action` gate, Code-Complete Blueprint Rule, and zero-retry Failure Report protocol.

- Confirm new or changed product behaviour, material assumptions, and requirement conflicts with the user before implementing; continue independent authorised work while waiting.
- Do not edit `AGENTS.md` or `docs/PLAN.md` without explicit approval (general task permission does not include them; explain the proposed change first).
- After any approved edit to `docs/PLAN.md`, name the affected sections and summarize each change in the final response.

## Implementation

- Strictly no comments in code (no `//`, `///`, `//!`, or `/* */` comments).
- Keep changes small and focused; avoid speculative features, unnecessary abstractions, or unapproved stack/dependency changes.
- Follow `docs/DESIGN.md`: honour the single-signal rule, make shared UI changes in the owning component family (passing view variations as inputs), and verify all affected views.
- Route all text and segmented inputs through the shared helpers in `src/ui/components/` (never raw `egui::TextEdit`); structured/formatted inputs must normalize valid values to their canonical displayed format on unfocus (leaving invalid raw text untouched) and share one formatter across init, stepping, and blur.
- Do not invent colors (no new RGB/hex/HSL values, `tint()`, or alpha variants, including in gallery/fallback UI); reuse existing color tokens and roles in `src/ui/theme.rs` (only existing transition interpolations between them are allowed). If no existing token fits, propose the color value and role for explicit user approval first, then define approved colors in `src/ui/theme.rs` and document them in `docs/DESIGN.md`.
- Keep local JSON storage only (no sync, migration, backups, or exports); reject unsupported formats without overwriting them.
- Avoid repeated full-data scans, unbounded rendering, and blocking disk I/O in interaction paths; measure representative workloads before claiming performance gains.
- Follow `docs/TESTING.md` when adding or modifying tests (domain placement, shared helpers, timeless behavioral names, and single-invariant specs).
- Verify task, recurrence, persistence, and interaction behaviour with focused tests, performance checks, and desktop validation.
