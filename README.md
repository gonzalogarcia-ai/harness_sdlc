# harness_sdlc

AI-native SDLC harness, built in Rust. The first tool in this repository is
**PR Preflight**: a pre-review layer for GitHub pull requests that prepares
context, runs deterministic checks, suggests reviewers and surfaces risks
with evidence before a human reviewer starts reading.

> Un harness para un SDLC nativo en IA, construido en Rust. La primera
> herramienta es **PR Preflight**: una capa previa al code review que prepara
> el contexto del PR, aplica checks deterministas, sugiere reviewers y
> señala riesgos con evidencia.

This README is the orientation document for someone new to the repository:
what it is, why it exists, how to run it and how it is put together. The
iteration-by-iteration history lives in [`CHANGELOG.md`](CHANGELOG.md).

## What

PR Preflight analyses the diff of a pull request (or any two git refs) and
produces one report, as Markdown for humans and versioned JSON for machines:

- intent, change groups and a suggested reading order;
- deterministic rules for PR size, mixed scope, documentation, changelog,
  associated tests, Terraform risk patterns, likely secrets and dependency
  manifests;
- suggested reviewers from `CODEOWNERS`, ranked by how many changed files
  each owner covers (suggestion only, never an automatic review request);
- an optional LLM-generated context pack, validated against the actual diff
  so invented file citations never reach the PR;
- in GitHub, a single summary comment that is updated in place, plus
  `preflight:*` labels and report artefacts.

It is read-only over code: no auto-approval, no auto-merge, no edits, and
the rules are advisory — they never block a merge.

## Why

Code review is slow when reviewers arrive late or the wrong reviewer is
asked, pull requests are large, context is missing, documentation drifts
and automated checks stop at what each project already has. PR Preflight
attacks that preparation layer of the software development life cycle
instead of trying to replace the reviewer: it leaves every PR ready to
review before a human starts reading.

The project has three intertwined goals:

1. **Method** — develop spec-first with [Spec Kit](https://github.com/github/spec-kit):
   constitution, specification, plan and tasks before code.
2. **Product** — a Rust application that does the pre-review work.
3. **Automation** — progressively automate parts of the SDLC flow, starting
   with the preparation layer of code review.

## Functional context

Where PR Preflight sits in a team's flow:

1. A developer opens (or updates) a pull request.
2. The GitHub Action runs PR Preflight on the diff against the base branch.
3. The author immediately sees, in one comment, whether the PR is too large
   or mixes scopes, which documentation or tests are missing, which risk
   patterns fired, and whom to ask for review.
4. The reviewer starts from the context pack and reading order instead of a
   cold diff, and spends their time on judgement, not orientation.
5. The `preflight:skip` label opts a PR out; configuration in
   `.pr-preflight.yml` adapts thresholds, areas and rules per repository.

The same analysis runs locally from the CLI, with no GitHub involved, which
is how it is developed and evaluated.

## Quick start

Requirements: a Rust toolchain (`cargo`) and `git`. No other runtime
dependencies; the binary is a single crate with no `tokio` and no `git2`
(the diff comes from the `git` subprocess, HTTP uses a blocking client).

```bash
cargo build --release

# Analyse a branch against main in any local repository
./target/release/pr-preflight analyze \
  --repo /path/to/repo --base main --head feature-branch \
  --pr-title "My change"

# Machine-readable report
./target/release/pr-preflight analyze \
  --repo /path/to/repo --base main --head feature-branch --format json

# Validate configuration (.pr-preflight.yml in the analysed repo)
./target/release/pr-preflight config check --repo /path/to/repo

# Validate the evaluation fixtures, then run them
./target/release/pr-preflight eval fixtures/prs --check
./target/release/pr-preflight eval fixtures/prs --mock-llm
```

A sample report generated from a real diff lives in
[`examples/sample-report.md`](examples/sample-report.md), and a complete
example configuration in
[`examples/.pr-preflight.yml`](examples/.pr-preflight.yml).

### GitHub Action

Copy [`examples/pr-preflight-workflow.yml`](examples/pr-preflight-workflow.yml)
to `.github/workflows/pr-preflight.yml` in the repository you want to
analyse. The composite action in [`action.yml`](action.yml) downloads the
released binary, verifies its checksum, publishes or updates the single
summary comment, applies `preflight:*` labels and uploads the Markdown and
JSON reports as artefacts. Permissions stay minimal: `contents: read` and
`pull-requests: write`. The action uses the `pull_request` event, never
`pull_request_target` with a fork checkout.

## Configuration

Per-repository behaviour lives in `.pr-preflight.yml` in the analysed
repository (size thresholds, area globs, rule severities, documentation
requirements, LLM limits, labels, reviewer suggestions). Environment
variables cover credentials and provider settings; see
[`.env.example`](.env.example) for the annotated template:

| Variable | Required | Purpose |
|---|---|---|
| `GITHUB_TOKEN` | Only to post the comment / apply labels | Token with `pull-requests: write`. In the Action it is wired from the `github-token` input. |
| `PREFLIGHT_LLM_API_KEY` | Only with `--llm` | API key for an OpenAI-compatible `/chat/completions` endpoint. |
| `PREFLIGHT_LLM_MODEL` | Only with `--llm` | Model name; overrides `llm.model` in `.pr-preflight.yml`. |
| `PREFLIGHT_LLM_BASE_URL` | No | Provider base URL; defaults to the OpenAI API. |

The binary reads these from the process environment; it does not load a
`.env` file by itself, so export them in your shell or CI. Without the LLM
variables the deterministic report is produced on its own — that is the
default and the fork-PR path.

## Repository structure

```text
.
├── .specify/memory/constitution.md  # Spec Kit constitution (project principles)
├── .github/workflows/               # CI, release and dogfooding workflows
├── .env.example                     # Annotated environment variables
├── action.yml                       # Composite GitHub Action
├── CHANGELOG.md                     # Iteration-by-iteration history
├── docs/
│   ├── adr/                         # Architecture decision records
│   ├── design-and-backlog.md        # Original design and backlog
│   ├── evaluation.md                # Building the real annotated dataset
│   ├── reviewer-routing.md          # CODEOWNERS suggestion semantics
│   └── spec-kit.md                  # How iterations are developed
├── examples/                        # Sample config, workflow, CODEOWNERS, report
├── fixtures/prs/                    # Synthetic annotated PRs for eval
├── specs/                           # Spec Kit features: NNN-name/{spec,plan,tasks}.md
├── src/
│   ├── main.rs, cli.rs              # CLI: analyze, config check, eval
│   ├── config.rs                    # .pr-preflight.yml parsing and validation
│   ├── git.rs                       # Diff extraction via git subprocess
│   ├── model.rs                     # Report and domain types
│   ├── rules/                       # Deterministic PF rules
│   ├── reviewers.rs                 # CODEOWNERS parsing and suggestions
│   ├── report.rs                    # Markdown rendering
│   ├── github.rs                    # Summary comment and labels client
│   ├── llm/                         # Context pack: trait, mock, HTTP client
│   └── eval.rs                      # Fixture evaluation and per-rule metrics
└── tests/integration.rs             # End-to-end tests
```

## Technical components

```mermaid
flowchart LR
    subgraph inputs [Inputs]
        PR[Pull request diff<br/>git base..head]
        CFG[.pr-preflight.yml]
        CO[CODEOWNERS]
        ENV[Environment<br/>tokens and LLM settings]
    end

    subgraph core [pr-preflight binary - Rust, one crate]
        GIT[git.rs<br/>diff extraction]
        RULES[rules/<br/>deterministic PF rules]
        REV[reviewers.rs<br/>CODEOWNERS routing]
        LLM[llm/<br/>context pack + citation validation]
        REP[report.rs<br/>Markdown and JSON report]
        EVAL[eval.rs<br/>fixtures and per-rule metrics]
    end

    subgraph outputs [Outputs]
        COMMENT[Single summary comment<br/>and preflight:* labels]
        ART[Report artefacts]
        LOCAL[Local stdout / file]
    end

    PR --> GIT
    CFG --> RULES
    CFG --> REV
    CO --> REV
    ENV --> LLM
    GIT --> RULES
    GIT --> REV
    GIT --> LLM
    RULES --> REP
    REV --> REP
    LLM --> REP
    REP --> COMMENT
    REP --> ART
    REP --> LOCAL
    EVAL -.-> RULES
    EVAL -.-> LLM
```

The LLM is optional and off by default. When enabled, the diff is treated
as untrusted data, likely secrets are redacted and the diff is truncated
before anything leaves the machine; every cited file path is validated
against the real diff, invented citations are dropped, there is one retry
with the validation error as feedback, and then clean degradation to the
deterministic report.

## Critical project decisions

The full reasoning lives in the constitution and ADRs; these are the
decisions that shape everything else:

- **Rust end to end** ([ADR 0001](docs/adr/0001-rust-end-to-end.md)): CLI,
  rule engine, GitHub client, LLM integration and evaluation harness in one
  crate. Python, React and Terraform appear only as code analysed by rules,
  never as project dependencies.
- **Deterministic first** ([ADR 0002](docs/adr/0002-deterministic-first.md)):
  anything decidable deterministically is a rule with a stable ID, a
  severity and a suppression path. The LLM only produces a context pack,
  and the tool degrades cleanly without it.
- **Read-only and low noise**: at most one updatable comment per PR,
  findings few and actionable, suggestions instead of automatic actions. A
  false positive costs more trust than a missed nit.
- **Spec before code**: every iteration starts as a Spec Kit feature under
  `specs/NNN-name/` with spec, plan and tasks, checked against the
  [constitution](.specify/memory/constitution.md), before implementation.
- **Evidence before tuning**: rule thresholds change only against the
  annotated real-PR dataset, measured per rule — never by relabelling
  fixtures or gut feeling.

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

Each rule can be disabled or re-severitised in `.pr-preflight.yml`.

## Results and metrics

Current state, measured on this repository (2026-12-25):

- **Release**: `v0.1.0` published with the Linux binary and SHA-256
  checksum; CI and release workflows active.
- **Tests**: 28 passing (`cargo test`), `cargo fmt --check` clean,
  `cargo clippy --all-targets -- -D warnings` clean.
- **Evaluation**: 12 synthetic fixtures, mean precision 1.00, mean recall
  1.00, mean manual utility 3.71/5, 1 deliberately invalid LLM citation
  dropped. Per rule, every PF rule fires in at least one fixture with no
  false positives or false negatives on the synthetic set.

Those evaluation numbers are smoke tests, not evidence about real pull
requests: the meaningful dataset of 20–30 real, annotated PRs is still to
be collected (see [`docs/evaluation.md`](docs/evaluation.md)), and no
precision claim in the wild is made until then.

## Limitations

- No annotated real-PR dataset yet, so thresholds are uncalibrated and
  per-rule precision/recall in the wild are unknown.
- The LLM context pack has not yet been exercised against a real provider
  in production conditions; the mock path and citation validation are
  tested.
- Reviewer suggestions read `CODEOWNERS` from the analysed checkout, not
  from the base branch as GitHub does when requesting reviews, and do not
  validate that named users or teams exist.
- No automatic review requests, assignments or stale-PR nudges yet; those
  need a GitHub App and trust the tool has not earned yet.
- Terraform rules are pattern-based, not a real HCL parser.
- No licence chosen yet.

## Development

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo run -- eval fixtures/prs --mock-llm
```

If you are picking this repository up, read in this order: the
[constitution](.specify/memory/constitution.md), the
[Spec Kit workflow](docs/spec-kit.md), the latest directory under
[`specs/`](specs/), then the module map in
[Repository structure](#repository-structure). Design and backlog:
[`docs/design-and-backlog.md`](docs/design-and-backlog.md). Decisions:
[`docs/adr/`](docs/adr/). History: [`CHANGELOG.md`](CHANGELOG.md).
