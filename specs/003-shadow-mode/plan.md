# 003 — Plan

## Approach

Small, additive changes, localized and append-only where possible: sibling
iterations are being prepared in parallel on other branches and will be
rebased, so this iteration avoids reformatting or restructuring shared
files.

### Mode (`shadow` | `comment`)

- `src/model.rs` (appended): a `Mode` enum (`Comment` default, `Shadow`),
  serialized lowercase, plus `RunMetadata` and `LlmProviderKind` for the
  report. `Mode` lives in the model because both configuration and the
  report need it, and configuration already depends on the model.
- `src/config.rs`: one appended `mode: Mode` field on `Config`, defaulting
  to `comment`. Invalid values fail `config check` through serde, like
  `RuleSetting` today.
- `src/cli.rs`: appended `--mode` flag on `analyze` (clap `ValueEnum`
  mirroring `Mode`) and a pure `resolve_mode(config, flag)` helper — flag
  wins. In shadow mode the GitHub client is never constructed: no writes,
  no reads (the `preflight:skip` label check is skipped too, and that is
  logged), and no token/owner/repo is required. This is stronger than
  guarding each write call: there is no client to write with.
- The set of writes a run would perform is computed by a pure function,
  `planned_github_writes(mode, post_comment, apply_labels, labels_enabled)`,
  returning an empty list in shadow mode. `analyze` executes exactly that
  list, so "zero writes in shadow" is unit-testable without network.
- `action.yml`: appended `mode` input (default `comment`), forwarded as
  `--mode`. Existing workflows are unaffected.

### Recorded LLM provider

- New `src/llm/recorded.rs`: `RecordedLlmClient` implementing the existing
  `LlmClient` trait, replaying replies from a file. Format: if the file
  parses as a JSON array, each element (string, or object serialized back
  to text) is one reply, consumed in order; otherwise the whole file is a
  single raw reply. When replies run out, the last one repeats, so a
  single invalid reply deterministically exercises retry-then-degrade.
- `src/llm/mod.rs`: one appended `pub mod recorded;` line.
- `src/cli.rs`: appended `--llm-recorded <path>` flag (conflicts with
  `--no-llm`), falling back to `PREFLIGHT_LLM_RECORDED_FILE`, consistent
  with `PREFLIGHT_LLM_MODEL` / `PREFLIGHT_LLM_BASE_URL`. Selecting it
  enables the context pack and bypasses the API-key requirement; the pack
  still goes through `generate_context_pack`, so citation validation,
  retry and degradation are the production code path.
- Fixture: `fixtures/llm/recorded-context-pack.json`, a realistic reply
  citing `src/cli.rs`, `src/config.rs` and `src/github.rs`.

### Run metadata

- `Report` gains an additive `run: RunMetadata` field
  (`#[serde(default)]`, so pre-003 JSON still deserializes;
  `schema_version` stays 1 because nothing existing changes meaning).
  Defaults are `comment` / `none`, matching historical behaviour.
- `analyze` fills it from the resolved mode and the provider actually used
  (`none` when disabled, `recorded`, otherwise `http`; `mock` exists for
  completeness with the eval harness vocabulary).

### Documentation

- `docs/shadow-mode.md`: pilot guide (workflow snippet with the shadow
  input, two-week collection checklist, exit criteria) and the manual
  procedure to record a real provider reply into the fixture format.
- `README.md` and `.github/workflows/*` are not touched (parallel
  iterations; workflow writes are also restricted).

## Constitution check

- **I. Rust end to end** — all logic in Rust; YAML only gains one Action
  input. ✔
- **II. Deterministic first** — shadow mode and recorded replay are
  deterministic; the recorded provider feeds the same citation validation
  as HTTP. No new rule, so no new `PFxxx`. ✔
- **III. Read-only and low noise** — shadow mode writes strictly less than
  today (nothing); comment mode is unchanged. ✔
- **IV. Spec before code** — this spec/plan/tasks set is committed before
  any code. ✔
- **V. Verifiable in minutes** — fmt, clippy, tests and eval gate the
  iteration; new behaviour has tests for both the firing and silent case
  (writes planned in comment mode, none in shadow). ✔
- **VI. Secrets and untrusted content** — recorded files are local input
  treated as untrusted model output: parsed and citation-validated, never
  executed or echoed raw into the report. No credential is needed, logged
  or stored. ✔

## Risks and alternatives

- **Parallel-branch conflicts** in `src/cli.rs`, `src/config.rs`,
  `src/model.rs`, `action.yml`, `tests/integration.rs`. Mitigated by
  append-only edits and one new module/file per concern; the only
  structural edit is the `run` field on `Report` and its two construction
  sites.
- **Shadow mode skipping the `preflight:skip` read**: a PR labelled skip
  still gets analysed (but nothing is written). Accepted: the pilot wants
  data on every PR, and requiring a token would weaken the guarantee.
  Documented in the guide.
- **Recorded file format**: a bespoke envelope (metadata + replies) was
  considered and rejected; raw reply text (or a JSON array of replies) is
  what a provider actually returns and keeps recording a copy-paste.
- **Repeating the last reply** when the queue empties could mask a
  mis-recorded fixture; accepted because it makes single-reply degradation
  deterministic, and the call count is observable in tests.
