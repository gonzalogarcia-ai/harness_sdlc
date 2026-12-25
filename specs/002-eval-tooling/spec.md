# 002 — Evaluation tooling

## Why

The eval harness (PF-22) reports mean precision/recall over three synthetic
fixtures. The meaningful dataset — 20–30 real, annotated PRs (PF-21) — depends
on the maintainer collecting PRs only he can access, and threshold tuning
(PF-23) depends on that dataset. This iteration removes every other blocker so
the dataset is plug-and-play when it arrives, and makes the metrics
decision-grade: aggregate means hide which rule is noisy, and a malformed or
mislabelled fixture silently corrupts the numbers a tuning decision rests on.

## What

1. **Per-rule metrics.** `eval` reports, for every known rule, true positives,
   false positives, false negatives, precision and recall across the fixture
   set, in addition to the existing per-fixture table and aggregates. A ratio
   with a zero denominator is reported as `n/a`, never as a misleading 0 or 1.
2. **Fixture validation.** A fixture set can be checked before it is trusted:
   required fields present and well-typed, expectations referencing only known
   rule IDs, no duplicate fixture names, no duplicate entries inside a
   fixture, annotation scores in range, and patches that belong to a changed
   file. Every problem is reported against its file; one bad file does not
   hide the errors in the others.
3. **Fixture coverage.** The synthetic set grows from 3 to about a dozen
   fixtures so every current rule (PF001, PF002, PF101, PF102, PF201, PF202,
   PF301–PF303, PF401, PF402) has at least one firing case, alongside clean
   cases where the same rules stay silent. Expectations describe what the
   rules actually do today; a surprising misfire is documented as a finding,
   not papered over by relabelling or by retuning a rule in this iteration.
4. **Dataset guide.** Documentation that lets the maintainer build the real
   dataset without further design work: how to select 20–30 PRs, an
   anonymization checklist, the annotation format, where private fixtures
   live so they never enter git, a copy-paste fixture template, and how to
   read per-rule precision/recall to decide PF-23 threshold changes.

## Out of scope

- Collecting or annotating real PRs (PF-21, needs the maintainer).
- Retuning thresholds or rule logic (PF-23, needs the real dataset).
- Changes to the report, the GitHub Action, or workflows.
- README edits (a sibling iteration owns the README this round).

## Acceptance criteria

- `eval fixtures/prs --mock-llm` prints the existing fixture table and
  aggregates plus a per-rule table covering all eleven rules; the JSON format
  carries the same per-rule data additively.
- Precision/recall show `n/a` exactly when their denominator is zero.
- A validation mode checks a fixture file or directory, reports every problem
  per file, and exits non-zero if any fixture is invalid; `eval` itself
  refuses to run on an invalid set rather than publish corrupt metrics.
- The expanded fixture set passes validation, every rule fires in at least
  one fixture, several fixtures expect no findings, and mean precision/recall
  over the set reflect the labels as written.
- The dataset guide covers selection, anonymization, annotation, private
  storage, a template, and reading the metrics for PF-23.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test` and `cargo run -- eval fixtures/prs --mock-llm` all pass.
