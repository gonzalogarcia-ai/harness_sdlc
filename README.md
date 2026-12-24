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
- deterministic rules for size, scope, documentation, associated tests and
  Terraform risk patterns;
- an optional LLM-generated context pack, validated against the actual diff;
- read-only behaviour over code: no auto-approval, no auto-merge, no edits.

## Status

Design phase. The technical design and the backlog, cut into weekly
milestones, live in
[`docs/design-and-backlog.md`](docs/design-and-backlog.md).

The implementation is Rust end to end: CLI, rule engine, GitHub client, LLM
integration and evaluation harness. Python, React and Terraform appear only as
code analysed by the rules.

## Roadmap

1. **Milestone 0** — Rust CLI that analyses a git diff and renders a report.
2. **Milestone 1** — Deterministic rules and per-repository configuration.
3. **Milestone 2** — GitHub Action publishing one summary comment per PR.
4. **Milestone 3** — LLM context pack with citation validation.
5. **Milestone 4** — Evaluation on real pull requests and portfolio polish.

## Licence

Not chosen yet.
