# Multi-Agent Middleman Workflow

> **Opt-In Activation:** This workflow applies **only** when the prompt explicitly includes `Workflow: Multi-Agent Middleman`. When prompting Antigravity directly without that marker, ignore this document's middleman constraints (including the `Git Action` gate, Code-Complete Blueprint Rule, and zero-retry Failure Report).

## 1. Purpose & Quota-Isolated Roles

- **`gemini.google.com` (Gemini 4 Neon — Architect, Primary Code Author, Debugger & Release Gate):** Runs on read-only repository context. Handles architecture, planning, authoring all Rust code verbatim, debugging, and release gating.
- **Antigravity (Single Gemini 4 Hydrogen Executor — Deterministic Patch Applier, Local CI Runner & Git Committer):** Runs on the local machine. Applies provided patches deterministically without improvising implementations, runs local CI checks, and executes Git operations to preserve Antigravity usage quota.

## 2. Middleman Loop

1. **Load Context in `gemini.google.com`:** For a fresh chat session, generate a flat text bundle so `gemini.google.com` bypasses archive-extraction limits and sees exact file contents plus the current commit SHA:
   ```bash
   {
     printf 'Snapshot Base: %s\n' "$(git rev-parse HEAD)"
     git ls-files -- ':(exclude)Cargo.lock' ':(exclude)LICENSE' ':(exclude)src/ui/tests.rs' | while IFS= read -r f; do
       printf '\n===== %s =====\n' "$f"
       cat "$f"
     done
   } > /tmp/taskview-context.txt
   ```
   *(Attach `src/ui/tests.rs` separately or include it when adding UI tests.)*
2. **Plan & Author in `gemini.google.com`:** Design the change and output a self-contained Handoff Prompt as a standalone Markdown file (`handoff.md`) in the document editor—never as an inline chat code block—so nested code fences never break formatting.
3. **Execute in Antigravity:** Open a fresh Hydrogen session, paste the contents of `handoff.md`, apply the targeted changes, and run local CI checks.
4. **Circuit-Breaker on Failure:** If any check fails, stop immediately and output a Failure Report for `gemini.google.com`.
5. **Land or Hold:** Execute the prompt's `Git Action` (`COMMIT & PUSH` vs `HOLD`).
6. **Context Sync:** After every `COMMIT & PUSH`, Antigravity automatically writes `/tmp/taskview-sync.diff` (from `Snapshot Base..HEAD`, or `git show HEAD` if omitted) so you can attach that file directly into `gemini.google.com` (starting a fresh chat with a fresh `/tmp/taskview-context.txt` only after large multi-file milestones).

## 3. Handoff Prompt Contract

Every Handoff Prompt from `gemini.google.com` is generated as a standalone Markdown file (`handoff.md`) and provides these standard sections:

- `Workflow`: Must be `Multi-Agent Middleman` to activate this workflow.
- `Mode`: Execution mode (e.g., Single Cheap Executor; do not spawn supervisor/orchestrator agents).
- `Git Action`: Explicit landing instruction (`COMMIT & PUSH` or `HOLD`).
- `Snapshot Base`: Commit SHA currently loaded in `gemini.google.com` (optional; falls back to `git show HEAD` if omitted).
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
- **Automatic `/tmp` Diff Export:** Immediately after every successful `git commit` and `git push`, run:
  ```bash
  git diff <Snapshot Base>..HEAD > /tmp/taskview-sync.diff
  ```
  *(If `Snapshot Base` is omitted from a prompt, fall back to `git show HEAD > /tmp/taskview-sync.diff`.)*
  Confirm in the final output that `/tmp/taskview-sync.diff` has been written so the user can attach that file directly into `gemini.google.com` (starting a fresh chat with a new `/tmp/taskview-context.txt` only after large multi-file milestones).
- **Documentation Hygiene:** Update `docs/PLAN.md` or `docs/DESIGN.md` whenever a prompt includes architectural or milestone changes.
