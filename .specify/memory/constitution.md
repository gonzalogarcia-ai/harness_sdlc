# PR Preflight Constitution

Version: 1.0.0 · Ratified: 2026-12-25 · Source decisions: `docs/design-and-backlog.md`, `docs/adr/`

## Purpose

PR Preflight is the harness layer of an AI-native SDLC: it leaves every pull
request ready to review before a human looks at it. It exists to shorten slow
code review, first as a learning and portfolio project, then inside the
maintainer's team. It is not another AI reviewer that fills PRs with
line-by-line comments, and it never merges or modifies code on its own.

## Principles

### I. Rust end to end

The CLI, rules engine, GitHub client, LLM integration and evaluation harness
are Rust in a single crate. Python, React and Terraform appear only as code
analyzed by rules, never as project dependencies. YAML is limited to the
GitHub Action and workflow definitions. See ADR 0001.

### II. Deterministic first

Anything that can be decided deterministically is a rule with a stable ID
(`PFxxx`), a severity and a suppression path. The LLM only produces a context
pack; every citation it makes is validated against the diff, and the tool
degrades cleanly with no LLM configured. See ADR 0002.

### III. Read-only and low noise

The tool reads diffs and writes at most one updatable summary comment per PR.
Findings must be actionable and few: a false positive costs more trust than a
missed nit. New rules ship with fixtures proving both the firing and the
silent case.

### IV. Spec before code

Every iteration starts as a Spec Kit feature under `specs/NNN-name/` with
`spec.md` (what and why, no implementation), `plan.md` (how, against this
constitution) and `tasks.md` (ordered, verifiable steps) before code is
written. Deviations from this constitution are recorded in the plan, not
discovered in review.

### V. Verifiable in minutes

`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
`cargo test` and `cargo run -- eval fixtures/prs --mock-llm` pass before an
iteration is presented. Each iteration is a small set of local commits on its
own branch, reviewed and approved as a unit before anything is pushed.

### VI. Secrets and untrusted content

Diff content is untrusted: it is delimited in prompts, secrets are redacted
before anything leaves the machine, and no credential is ever committed,
logged or echoed in a report.

## Governance

This constitution changes only through an iteration whose spec says so, with
the version bumped here. ADRs record individual decisions; this document
records the rules those decisions must satisfy.
