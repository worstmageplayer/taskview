# Multi-Agent Middleman Workflow

## 1. Purpose & Quota-Isolated Roles

- **`gemini.google.com` (Architect & Release Gate):** Runs a stronger reasoning model on a read-only repository snapshot. Handles architecture, planning, debugging, and release gating.
- **Antigravity (Local Executor):** Runs as a single cheap executor on the local machine. Executes targeted edits, local CI checks, and Git operations to preserve Antigravity usage quota.

## 2. Middleman Loop

1. **Plan & Scope in `gemini.google.com`:** Design the change and generate a self-contained Handoff Prompt.
2. **Execute in Antigravity:** Apply the targeted changes and run local CI checks.
3. **Circuit-Breaker on Failure:** If any check fails, stop immediately and output a Failure Report for `gemini.google.com`.
4. **Land or Hold:** Execute the prompt's `Git Action` (`COMMIT & PUSH` vs `HOLD`).
5. **Context Sync:** Paste `git show` or `git diff` into chat for minor follow-ups, or open a fresh `gemini.google.com` chat and re-import the repository after larger commit batches.

## 3. Handoff Prompt Contract

Every Handoff Prompt from `gemini.google.com` provides these standard sections:

- `Mode`: Execution mode (e.g., Single Cheap Executor; do not spawn supervisor/orchestrator agents).
- `Git Action`: Explicit landing instruction (`COMMIT & PUSH` or `HOLD`).
- `Goal`: Concise summary of the intended outcome.
- `Context to Read First`: Specific files to read before making edits.
- `Target Files`: Exact files to create or modify.
- `Out of Scope`: Files, directories, or behaviours that must not be touched.
- `Implementation Requirements`: Concrete, step-by-step specifications.
- `Acceptance Criteria`: Verifiable conditions for completion.

## 4. Verification & Zero-Retry Circuit Breaker

Run `cargo fmt` (auto-fix formatting allowed), followed by the exact lint and test commands defined in `.github/workflows/ci.yml`:

```bash
cargo fmt
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked
```

- **Zero-retry rule:** Do not attempt speculative fix loops on compiler, Clippy, or test failures. Stop immediately, do not commit, and never weaken or delete existing test assertions unless explicitly instructed.
- **Failure Report Template:** When a check fails, output a fenced block containing:

```text
Failed Command: <exact command that failed>
Modified Files: <list of files created or modified>
Verbatim Error Output:
<exact compiler, clippy, or test output>
Observed Discrepancy: <any differences between live files and prompt assumptions, or "None">
```

## 5. Git Gate & Documentation Hygiene

- **Git Gate:** Only run `git commit` and `git push` when the prompt explicitly states `Git Action: COMMIT & PUSH` **and** all CI checks pass.
- **Documentation Hygiene:** Update `docs/PLAN.md` or `docs/DESIGN.md` whenever a prompt includes architectural or milestone changes.
