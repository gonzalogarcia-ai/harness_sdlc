# 001 — Tasks: suggested reviewers from CODEOWNERS

Ordered; each task is independently verifiable. Check off as they land.

- [x] T1. Spec Kit artifacts (`spec.md`, `plan.md`, `tasks.md`) committed
      before any code.
- [x] T2. `src/reviewers.rs`: `CODEOWNERS` parsing (comments, blank
      lines, `@user` / `@org/team` / email owners, ownerless rule clears
      ownership) with unit tests.
- [x] T3. In-crate glob matcher: anchored, basename-at-any-depth, `*`,
      `?`, `**`, directory patterns, literal-directory prefix; unit
      tests per semantic, including `docs/*` not matching nested files.
- [x] T4. Aggregation: last-match-wins per file, rank by covered files
      desc then name, cap, exclude list, PR-author exclusion; unit tests.
- [x] T5. Config: `reviewers.enabled/max/exclude` appended to `Config`,
      validated in `validate()` (`max ≥ 1`, exclude entries well-formed);
      `config check` covers it; tests.
- [x] T6. Model + report: `SuggestedReviewer`, `Report.suggested_reviewers`
      in JSON, "Suggested reviewers" Markdown section omitted when empty.
- [x] T7. CLI wiring: locate `CODEOWNERS` (root → `.github/` → `docs/`)
      in `analyze`; failures become warnings; no GitHub writes, no new
      flag.
- [x] T8. Integration test with a temp repo; `examples/CODEOWNERS`;
      `docs/reviewer-routing.md`; example config block.
- [x] T9. Verification gate: `cargo fmt --check`,
      `cargo clippy --all-targets -- -D warnings`, `cargo test`,
      `cargo run -- eval fixtures/prs --mock-llm` — all green.
