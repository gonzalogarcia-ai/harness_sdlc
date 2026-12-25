# Changelog

Every iteration is recorded here. The README stays an orientation document
for newcomers; this file is where the history lives. Iterations are
developed spec-first with Spec Kit (see `docs/spec-kit.md`), so each entry
links its specification.

## Unreleased

### Iteration 02 — Evaluation tooling

Spec: [`specs/002-eval-tooling/`](specs/002-eval-tooling/spec.md)

- Per-rule evaluation metrics: TP/FP/FN, precision and recall for each of
  the eleven PF rules, in the `eval` table and additively in its JSON
  output. Zero denominators report `n/a`, never a misleading 0 or 1.
- Fixture validation with `eval --check`; `eval` refuses to publish metrics
  over an invalid fixture set.
- Synthetic fixtures expanded from 3 to 12, covering every rule's firing
  and silent cases.
- `docs/evaluation.md`: guide to building the real annotated dataset
  (selection, anonymization, annotation format, private storage, reading
  per-rule metrics before tuning thresholds).
- README refreshed as a newcomer orientation document, and this changelog
  started.

## 2026-12-25

### Iteration 01 — Suggested reviewers from CODEOWNERS

Spec: [`specs/001-reviewer-routing/`](specs/001-reviewer-routing/spec.md)

- Spec Kit adopted: project constitution in `.specify/memory/` and the
  spec/plan/tasks iteration workflow in `docs/spec-kit.md`.
- Suggested reviewers from `CODEOWNERS` (root, `.github/` or `docs/`
  precedence, GitHub glob and last-match-wins semantics), ranked by covered
  files, in the Markdown report and as `suggested_reviewers` in JSON.
  Suggestion only: no review requests, no GitHub writes. Configurable via
  `reviewers.enabled`, `reviewers.max` and `reviewers.exclude`; the PR
  author is never suggested.

### v0.1.0 — PR Preflight MVP

- Rust CLI with `analyze`, `config check` and `eval`; deterministic rules
  PF001–PF402 for PR size/scope, documentation, associated tests, Terraform
  risk, likely secrets and dependency manifests.
- Markdown and versioned JSON reports; single updatable summary comment and
  `preflight:*` labels through the composite GitHub Action.
- Optional LLM context pack with citation validation against the diff and
  clean degradation without a provider.
- Evaluation harness with synthetic fixtures; CI and release workflows
  active, Linux binary and SHA-256 checksum published with the release.
