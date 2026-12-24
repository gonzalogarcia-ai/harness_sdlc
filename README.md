# harness_sdlc

AI-native SDLC harness, built in Rust. The first tool in this repository is
**PR Preflight**: a pre-review layer for GitHub pull requests that prepares
context, runs deterministic checks and surfaces risks with evidence before a
human reviewer starts reading.

> Un harness para un SDLC nativo en IA, construido en Rust. La primera
> herramienta es **PR Preflight**: una capa previa al code review que prepara
> el contexto del PR, aplica checks deterministas y señala riesgos con
> evidencia.

## Why

Code review is slow when reviewers arrive late, pull requests are large,
context is missing, documentation drifts and automated checks stop at what
each project already has. PR Preflight attacks that preparation layer instead
of trying to replace the reviewer:

- a single, updated summary comment per pull request;
- intent, change groups and a suggested reading order;
- deterministic rules for size, scope, documentation, associated tests,
  Terraform risk patterns, likely secrets and dependency manifests;
- an optional LLM-generated context pack, validated against the actual diff
  so invented file citations never reach the PR;
- read-only behaviour over code: no auto-approval, no auto-merge, no edits.

The implementation is Rust end to end: CLI, rule engine, GitHub client, LLM
integration and evaluation harness. Python, React and Terraform appear only as
code analysed by the rules. One crate, no `tokio`, no `git2`: the diff comes
from the `git` subprocess and HTTP uses a blocking client.

## Quick start

```bash
cargo build --release

# Analyse a branch against main in any local repository
./target/release/pr-preflight analyze \
  --repo /path/to/repo --base main --head feature-branch \
  --pr-title "My change"

# Machine-readable report
./target/release/pr-preflight analyze \
  --repo /path/to/repo --base main --head feature-branch --format json

# Validate configuration
./target/release/pr-preflight config check --repo /path/to/repo

# Run the evaluation fixtures
./target/release/pr-preflight eval fixtures/prs --mock-llm
```

A sample report generated from a real diff lives in
[`examples/sample-report.md`](examples/sample-report.md).

## Rules

| ID | Check | Default severity |
|---|---|---|
| PF001 | Large PR (lines or files over threshold) | warning |
| PF002 | Mixed scope across backend, frontend and infra | warning |
| PF101 | Code changed without associated documentation | warning |
| PF102 | No changelog entry | info |
| PF201 | Python module changed without an associated test change | warning |
| PF202 | React component changed without an associated test change | warning |
| PF301 | Terraform IAM wildcard permission | risk |
| PF302 | Terraform public exposure | risk |
| PF303 | Terraform backend, provider or version change | warning |
| PF401 | Likely secret added in the diff (value never printed) | risk |
| PF402 | Dependency manifest changed | info |

Rules are advisory: they never block a merge. Each one can be disabled or
re-severitised in `.pr-preflight.yml`; see
[`examples/.pr-preflight.yml`](examples/.pr-preflight.yml).

## GitHub Action

Copy [`examples/pr-preflight-workflow.yml`](examples/pr-preflight-workflow.yml)
to `.github/workflows/pr-preflight.yml` in the repository you want to
analyse. The composite action in [`action.yml`](action.yml) downloads the
released binary, verifies its checksum, publishes or updates the single
summary comment, applies `preflight:*` labels and uploads the Markdown and
JSON reports as artefacts. The `preflight:skip` label disables it per PR.

Permissions stay minimal: `contents: read` and `pull-requests: write`. The
action uses the `pull_request` event, never `pull_request_target` with a fork
checkout.

> The action needs a published release of this repository. The CI and
> release workflow definitions live in
> [`docs/github-workflows/`](docs/github-workflows/README.md) until the owner
> moves them to `.github/workflows/` (the integration that published this
> repo cannot write workflow files). Tagging `v0.1.0` then publishes the
> Linux binary with its SHA-256 checksum.

## LLM context pack

Optional and off by default. With `--llm`, `PREFLIGHT_LLM_API_KEY` and a model
(`llm.model` in configuration or `PREFLIGHT_LLM_MODEL`), PR Preflight calls an
OpenAI-compatible `/chat/completions` endpoint
(`PREFLIGHT_LLM_BASE_URL` to override) and asks for a structured context pack:
intent, change groups, reading order, risks, open questions and documentation
impact.

Safety properties:

- the diff is treated as untrusted data, never as instructions;
- likely secrets are redacted and the diff is truncated to
  `llm.max_diff_chars` before anything leaves the machine;
- every cited file path is validated against the real diff and invented
  citations are dropped;
- one retry with the validation error as feedback, then clean degradation to
  the deterministic report. Without a key — for example on fork PRs — the
  deterministic report is published on its own.

## Evaluation

`pr-preflight eval fixtures/prs --mock-llm` replays annotated fixture PRs
through the rules and the context-pack validation, and reports precision,
recall, invalid citations, manual utility scores and timings. The three
fixtures in this repository are synthetic smoke tests; the meaningful dataset
of 20-30 real, annotated PRs is still to be collected before drawing
conclusions about precision in the wild.

## Development

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Design, backlog and adoption plan:
[`docs/design-and-backlog.md`](docs/design-and-backlog.md). Decisions:
[`docs/adr/`](docs/adr/).

## Status and limitations

Implemented: CLI (`analyze`, `config check`, `eval`), diff analysis with
rename/binary/space handling, configuration, all PF rules, Markdown and
versioned JSON reports, GitHub summary comment and labels, LLM context pack
with mock and HTTP clients, evaluation harness, composite Action, and CI/release workflow
definitions ready to activate.

Not yet done, by design or because it needs real-world input: the annotated
dataset of real PRs, a shadow pilot on work PRs, reviewer routing and stale
PR nudges (needs a GitHub App), a real HCL parser for Terraform rules, and a
chosen licence.
