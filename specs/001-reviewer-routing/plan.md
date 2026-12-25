# 001 — Plan: suggested reviewers from CODEOWNERS

## Approach

A new deterministic module, `src/reviewers.rs`, owns everything about
`CODEOWNERS`: locating the file, parsing rules, matching patterns against
changed paths, and aggregating/ranking owners. `analyze` calls it after
the rules run and attaches the result to the `Report`; `report.rs` renders
it. No LLM involvement, no GitHub writes, no new CLI flag — the existing
`analyze` flow already has the repo path, the changed files, the config
and the PR author.

## Modules touched

- `src/reviewers.rs` (new): `Codeowners::parse`, `Codeowners::locate`
  (root → `.github/` → `docs/`), in-crate glob matcher, `suggest()`
  aggregation with ranking, cap, exclusions and author filtering. Unit
  tests live in the module.
- `src/model.rs`: `SuggestedReviewer { owner, files }` and
  `Report.suggested_reviewers` (serde `default`, always serialized so JSON
  consumers get a stable field; older JSON without it still parses).
- `src/config.rs`: `ReviewersConfig { enabled = true, max = 3, exclude }`
  appended to `Config` (append-only, to minimise conflicts with parallel
  iterations) plus validation in `Config::validate`, so `config check`
  covers it.
- `src/cli.rs`: in `analyze`, load `CODEOWNERS` from the repo working
  tree when enabled; a read/parse problem becomes a report warning, never
  a failed analysis. One new field in the `Report` literal.
- `src/report.rs`: "Suggested reviewers" Markdown section after Checks,
  omitted when empty; at most 5 paths listed per owner in Markdown (full
  list stays in JSON).
- `src/lib.rs`: `pub mod reviewers;`.
- `tests/integration.rs`: one integration-style test (temp repo with
  `CODEOWNERS` in `.github/`, config exclusions, Markdown + JSON
  rendering) appended at the end; the existing `Report` literal gains the
  new field.
- `examples/CODEOWNERS`, `examples/.pr-preflight.yml` (appended
  `reviewers:` block), `docs/reviewer-routing.md`.
- Not touched: `README.md`, `.github/workflows/*` (parallel iterations;
  README integration happens after rebase).

## Glob matcher: in-crate, no new dependency

`globset` is already a dependency, but its semantics are not
`CODEOWNERS` semantics (no last-match-wins across rules, different
anchoring/basename rules), so using it would mean translating patterns
into several globs per rule and still writing the rule engine around it.
A small segment-based matcher (~120 lines) implements exactly the
documented semantics and is directly unit-testable:

- Split pattern and path into `/` segments.
- Leading `/` anchors to root; a `/` anywhere else (except trailing)
  also anchors (gitignore rule). No slash at all: the pattern matches
  any single segment — basename at any depth, and if it matches a
  directory segment, everything under it.
- Trailing `/`: directory pattern — pattern segments must match a
  leading run of path segments, with at least one segment below.
- A literal (wildcard-free) anchored pattern that matches a leading
  directory also covers everything under it (`/build` owns
  `build/out/app.js`), mirroring gitignore. Wildcard patterns must match
  the whole path, so `docs/*` does not swallow `docs/nested/file.md`
  (GitHub's documented behaviour).
- `*` and `?` match within a segment; a `**` segment matches zero or
  more whole segments.
- Case-sensitive, like GitHub. No `!` negation, no `[...]` classes, no
  escaped spaces — GitHub does not support them in `CODEOWNERS` either.

Parsing: comments (`#…`) and blank lines ignored; first token is the
pattern, remaining tokens are owners kept only if they look like `@user`,
`@org/team` or an email; a pattern with no owners is kept as a rule that
clears ownership (GitHub semantics). Owner comparison (exclude list, PR
author) is case-insensitive and ignores a leading `@`.

## Constitution check

- I. Rust end to end: pure Rust, single crate, no new dependency. ✔
- II. Deterministic first: no LLM; same diff + same `CODEOWNERS` ⇒ same
  suggestion. Not a `PFxxx` rule because it is routing information, not a
  finding with severity; it can be disabled in config. ✔
- III. Read-only, low noise: suggestion only, capped at 3 by default,
  section omitted when empty, author never suggested. ✔
- IV. Spec before code: this spec/plan/tasks set is committed before any
  code. ✔
- V. Verifiable in minutes: fmt/clippy/test/eval gate; unit tests cover
  firing and silent cases. ✔
- VI. Secrets/untrusted content: `CODEOWNERS` is read from the local
  checkout; owners are rendered as-is (they are public identifiers in
  the repo), nothing leaves the machine. ✔

## Risks and alternatives

- **Working-tree vs PR head**: `CODEOWNERS` is read from the `--repo`
  checkout, which in CI is the PR head. A PR that edits `CODEOWNERS`
  therefore routes by its own new rules. GitHub itself uses the base
  branch version for review requests; matching that would need reading
  the file at the base ref via git. Accepted for this iteration
  (suggestion only, and the common case is an unchanged file); noted in
  `docs/reviewer-routing.md` as a known limitation and future fix.
- **Alternative: reuse `globset`** — rejected above; translation layer
  would be as much code as the matcher and harder to test against
  GitHub semantics.
- **Alternative: suggest from git blame/history** — out of scope; needs
  evaluation data we do not have yet (iteration 02 builds that tooling).
- **Parallel iterations**: config and model changes are append-only and
  localised; `Report` literals in `cli.rs`/`tests` are the known
  conflict-prone spots at rebase time.
