# Multi-Agent Middleman Workflow

## 1. Purpose & Quota-Isolated Roles

- **`gemini.google.com` (Gemini 4 Neon — Architect, Primary Code Author, Debugger & Release Gate):** Runs on a read-only repository snapshot. Handles architecture, planning, authoring all Rust code verbatim, debugging, and release gating.
- **Antigravity (Single Gemini 4 Hydrogen Executor — Deterministic Patch Applier, Local CI Runner & Git Committer):** Runs on the local machine. Applies provided patches deterministically without improvising implementations, runs local CI checks, and executes Git operations to preserve Antigravity usage quota.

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

### Code-Complete Blueprint Rule
- For all Rust and code-modification tasks, `gemini.google.com` (Neon) must supply exact `struct`/`enum`/`fn` signatures, anchored verbatim code blocks, and verbatim `#[test]` cases.
- Antigravity (Hydrogen) must apply the provided code as written. Only trivial mechanical glue (such as adding a missing `use` import or adjusting for minor line-offset drift) is permitted.
- Hydrogen must **never** redesign logic, invent alternative data structures, or write ad-hoc implementations. If the provided code triggers a compiler, Clippy, or test error, Hydrogen must immediately trip the Zero-Retry Circuit Breaker and return a Failure Report rather than rewriting the logic.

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
