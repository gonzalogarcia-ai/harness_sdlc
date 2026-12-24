# ADR 0001 — Rust end to end

Status: accepted, December 2026.

## Decision

PR Preflight is implemented in Rust throughout: CLI, deterministic rules,
GitHub client, LLM integration and evaluation harness. Python, React and
Terraform are only code analysed by the rules.

The crate is a single package with modules (`git`, `rules`, `llm`, `report`,
`github`, `eval`) and a `lib.rs` so logic is testable without the CLI. There
is no `tokio` (blocking HTTP is enough for two calls per run) and no `git2`
(the `git` subprocess with `-z` output handles renames, binaries and paths
with spaces predictably).

## Consequences

- One static binary for GitHub Actions; consuming repositories need no
  language runtime.
- Prompt and evaluation iteration happens in Rust tests and fixtures instead
  of notebooks, which is slower to explore but keeps one toolchain.
- The workspace split (`core`, `cli`, `github`) is deferred until it hurts.
