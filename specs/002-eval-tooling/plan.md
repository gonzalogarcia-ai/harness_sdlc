# 002 — Evaluation tooling: plan

## Approach

All changes stay inside the eval path; no rule logic is touched.

- **`src/eval.rs`** — the bulk of the work.
  - `RuleMetrics { rule_id, true_positives, false_positives,
    false_negatives, precision: Option<f32>, recall: Option<f32> }`, computed
    from per-fixture expected vs actual rule-ID sets. Ground truth is
    `expected_rule_ids` (what a human annotator says should fire);
    `confirmed_rule_ids` keeps its existing role in per-fixture precision.
    Rows cover every ID in `config::KNOWN_RULES` in order, plus any unknown
    ID that somehow appears, so coverage gaps are visible instead of absent.
  - `EvalSummary` gains `rule_metrics: Vec<RuleMetrics>` (additive in JSON);
    `to_markdown` appends a per-rule table after the fixture table.
  - Fixture loading keeps file paths (`load_fixture_files`) so validation can
    blame the right file. `check_fixtures(path)` parses each file
    independently, collects semantic errors per file (empty/duplicate names,
    empty file list, duplicate paths, unknown or duplicated rule IDs in
    expectations/confirmations, confirmations outside expectations,
    `utility_score` outside 1–5, patch keys with no matching changed file)
    and returns a report instead of failing on the first problem.
  - `Fixture` gains `deny_unknown_fields` (a typo'd key is an error, not a
    silently empty expectation) and an optional `notes` field for annotation
    context. `eval::run` validates first and errors with the full list.
- **`src/cli.rs`** — append-only: `eval --check` validates and prints the
  per-file report, exiting non-zero on any error, without running the rules.
  A flag on the existing subcommand, not a new subcommand, keeps the CLI
  surface and merge surface minimal while sibling iterations run in parallel.
- **`fixtures/prs/`** — nine new synthetic fixtures (04–12), each isolating
  one behaviour: large PR, Terraform provider change, added secret,
  dependency manifest, and clean React/Python/docs/Terraform cases plus a
  changelog-only miss. Pretty-printed JSON for the new files so annotations
  are reviewable in a diff; existing files are left byte-identical.
- **`docs/evaluation.md`** — the dataset guide, including the template and
  the PF-23 reading guide. **`.gitignore`** gains `fixtures/private/` so real
  PR fixtures can live in the working tree without entering git.

## Constitution check

- **I. Rust end to end** — yes; fixtures remain data, docs remain Markdown.
- **II. Deterministic first** — metrics and validation are pure functions of
  the fixture set; no LLM involvement.
- **III. Read-only and low noise** — no new PR-visible output. The expanded
  fixtures prove firing *and* silent cases per rule, as required.
- **IV. Spec before code** — this directory is committed before any code.
- **V. Verifiable in minutes** — the four standard commands, plus
  `eval fixtures/prs --check` as the new one-liner.
- **VI. Secrets and untrusted content** — the PF401 fixture uses an obviously
  synthetic value; the anonymization checklist in the guide exists precisely
  so real secrets never reach a fixture. Validation never echoes patch
  content in error messages.

## Risks and alternatives

- **Parallel iterations.** Sibling branches touch `src/cli.rs` and possibly
  `tests/integration.rs`. Mitigation: CLI change is one appended flag and one
  appended match arm branch; tests are added, not rewritten; README and
  workflows are untouched.
- **`deny_unknown_fields` breaks a future fixture field.** That is the point:
  adding a field becomes a deliberate schema change. The `notes` field covers
  the foreseeable free-text need.
- **`eval` refusing invalid sets** could annoy if a real dataset has one bad
  file. Accepted: publishing metrics over a corrupt set is worse, and
  `--check` lists every problem in one pass so fixing is one round-trip.
- **Synthetic precision/recall will read 1.00.** Expected and explicitly
  documented as smoke-test numbers, not evidence about real PRs.
