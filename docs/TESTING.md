# Testing Conventions

Tests in `taskview` are organized as a domain-grouped behavioral specification, not a chronological log of prompts or bug fixes.

## 1. Where Tests Live

Choose the location based on what the test exercises:

- **`tests/` (`tests/behaviour.rs`, `tests/worker.rs`)**: Public-API end-to-end specifications for model logic, recurrence, persistence, and worker happy/error paths.
- **`src/ui/tests/<domain>.rs`**: Full-app UI harness tests (`AppHarness`), grouped by domain:
  - `calendar.rs`, `sidebar.rs`, `list.rs`, `editor.rs`, `finance.rs`, `events.rs`, `transitions.rs`, `notifications_undo.rs`, `layout_perf.rs`.
  - Add a new domain file only when introducing a distinct new UI area; otherwise place tests in the matching domain module.
- **`src/<module>/tests.rs`**: Internal-seam and standalone widget unit tests (e.g., `src/finance/tests.rs`, `src/worker/tests.rs`, `src/ui/editor/tests.rs`, `src/ui/components/notification/tests.rs`).
  - Extract a module's `#[cfg(test)] mod tests` to a sibling `tests.rs` file once it exceeds **~100–150 lines or ~5 tests** so tests do not drown out implementation code.
  - Keep small test blocks inline as `#[cfg(test)] mod tests`.

## 2. Shared Helpers and Harnesses

Do not duplicate `Draft` / `EventDraft` / `egui::Context` / worker setup boilerplate across test files.

- **Crate-internal tests (`src/`)**: Use `crate::test_support` (`src/test_support.rs`), which provides:
  - Builders: `date`, `draft`, `priced_draft`, `event_draft`, `tx_draft`, `rule`.
  - Worker/input/AccessKit helpers: `receive`, `send_command`, `key_event`, `pointer_button`, `control_rect`, `has_label`, `row_text_input_rect`, `find_label_center`, `label_center`, `collect_texts`.
  - Harnesses: `AppHarness` and `EditorHarness`.
- **Integration tests (`tests/`)**: Use `tests/common/mod.rs` (`mod common;`) for shared builders (`date`, `draft`, `draft_with_date`, `event_draft`, `repeating`, `sorted_occurrence_ids`, `receive`, `command`, `check_index`).
- When a new test needs a reusable builder or harness helper, extend `src/test_support.rs` or `tests/common/mod.rs` rather than copying setup code.

## 3. Naming, Granularity, and Avoiding Changelog Drift

- **Timeless behavioral names**: Name tests `<subject>_<condition>_<expected_behavior>`. Describe the invariant, never the prompt, redesign, or bug ticket that prompted it.
- **Single-invariant tests**: Prefer smaller tests that each verify one clear invariant so failures pinpoint exact regressions. Use a table-driven loop inside a test only when checking multiple inputs against the exact same invariant.
- **Update or merge instead of appending**: When behavior changes or a bug is fixed, update the existing domain spec or merge overlapping checks rather than appending a new regression test at the bottom of a file.

## 4. Assertions, Determinism, and Performance

- **Semantic over low-level assertions**: Prefer observable state, model outputs, and AccessKit labels/rects over fragile rendering internals. When a visual property must be asserted (such as a specific curve stroke width), reference the shared production constant (e.g., `BALANCE_CURVE_STROKE_WIDTH`) instead of a magic number.
- **Deterministic dates**: Never hardcode a date that assumes "today" is a specific calendar day. For tests that depend on the current day/month/year, derive dates relative to `Local::now().date_naive()`. For pure model/recurrence tests that do not depend on wall-clock time, use explicit fixed dates via `date(y, m, d)`.
- **Performance checks**: Keep manual release-mode workload benchmarks `#[ignore]`d in `src/ui/tests/layout_perf.rs`.
- **No comments**: Follow `AGENTS.md` — strictly no comments (`//`, `///`, `//!`, `/* */`) in test code either.

## 5. Do / Don't Examples

| Area | Don't | Do |
| :--- | :--- | :--- |
| **Naming** | `finance_redesign_keeps_chart_working` | `finance_balance_chart_renders_curve_with_configured_stroke` |
| **Naming** | `month_reclaims_the_pencil_space_on_cards` | `month_task_card_uses_full_width_and_supports_completion_and_keyboard_edit` |
| **Placement** | Append a new UI test to a catch-all file | Place it in `src/ui/tests/<domain>.rs` (or `src/ui/editor/tests.rs` for standalone `Editor` tests) |
| **Helpers** | Construct 12-field `Draft { ... }` literals in every test | Call `crate::test_support::draft(...)` or `common::draft(...)` |
| **Assertions** | Assert `(stroke.width - 2.2).abs() < 0.01` with a magic literal | Assert against the shared `BALANCE_CURVE_STROKE_WIDTH` constant or an AccessKit label |
| **Dates** | Hardcode `date(2026, 3, 29)` when testing "today" in the UI | Use `Local::now().date_naive()` and relative offsets |
