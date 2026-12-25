# 002 — Evaluation tooling: tasks

- [x] T1. Spec, plan and tasks committed before code.
- [x] T2. Per-rule metrics in `src/eval.rs`: `RuleMetrics`, aggregation over
      expected vs actual sets, `n/a` on zero denominators, Markdown table and
      additive JSON field. Unit tests for the math, including zero-division.
- [x] T3. Fixture validation: per-file error collection, semantic checks
      (names, duplicates, known rule IDs, score range, patch ownership),
      `deny_unknown_fields` + `notes` on `Fixture`, `eval --check` flag, and
      `eval` refusing an invalid set. Tests for each error class.
- [x] T4. Nine new fixtures (04–12) covering PF001, PF303, PF401, PF402
      firing cases and clean/silent cases; verify expectations against actual
      rule behaviour and document any surprise in `docs/evaluation.md`.
- [x] T5. `docs/evaluation.md` dataset guide with template and PF-23 reading
      guide; `.gitignore` entry for `fixtures/private/`.
- [x] T6. Integration test over the expanded set (count, per-rule coverage,
      validation passes); update the fixture-count assertion.
- [x] T7. Full verification: fmt, clippy `-D warnings`, tests,
      `eval fixtures/prs --mock-llm`, `eval fixtures/prs --check`.
