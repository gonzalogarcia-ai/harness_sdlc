# 003 — Shadow mode and recorded LLM responses

## Why

The next real-world steps for PR Preflight are a shadow pilot on work PRs
(issue #5, PF-25) and testing the context pack against a real LLM provider
(issue #4). Neither can happen yet: the pilot needs team agreement and the
provider test needs a key and a suitable PR. This iteration makes both safe
and rehearsable today:

- **Shadow mode** lets the tool run on real PRs producing the full report
  while guaranteeing zero GitHub writes, so precision can be measured before
  anyone sees a comment.
- **Recorded LLM responses** let the whole context-pack path — prompt,
  parsing, citation validation, retry, degradation — be exercised
  deterministically from a local file, with no provider, key or network.
  When a real provider is finally used, its reply can be saved and replayed
  forever as a regression fixture.

## What

### Shadow mode

- A `mode` setting with two values: `comment` (today's behaviour, the
  default) and `shadow`.
- Settable in `.pr-preflight.yml`, overridable per run from the CLI, and
  exposed as an input of the composite GitHub Action.
- In shadow mode the full analysis runs and the report is produced exactly
  as today (stdout, file, JSON, step summary, artefacts), but no GitHub
  write happens: no summary comment created or updated, no labels applied.
  The run logs clearly that writes were skipped because of shadow mode.
- Shadow mode must not require GitHub credentials or coordinates: a pilot
  can run with a read-only token, or none.

### Recorded LLM responses

- A deterministic LLM provider that replays reply text from a local file,
  selectable per run (flag, with an environment-variable fallback consistent
  with the existing LLM settings). Selecting it enables the context pack
  without an API key or network.
- A recorded file holds either one raw model reply, or a JSON array of
  replies consumed in order (so the retry path can be rehearsed: first reply
  rejected, second accepted).
- One recorded-response fixture ships in the repository, citing files of a
  representative diff, usable as a template for recording a real provider
  reply later.

### Run metadata

- The JSON report records how the run was produced: the mode
  (`shadow`/`comment`) and the LLM provider kind
  (`none`/`mock`/`recorded`/`http`), additively and backwards compatibly,
  so pilot data can be sliced by both.

### Pilot documentation

- A guide to running the shadow pilot: workflow snippet, what to collect
  over two weeks, exit criteria for enabling comments, and how to record a
  real provider response into the recorded fixture.

## Acceptance criteria

1. With `mode: shadow` in configuration, an analysis that would otherwise
   post a comment and apply labels performs zero GitHub writes and logs the
   skip; the report is still produced in full.
2. The CLI flag overrides the configuration value in both directions
   (`shadow` over `comment`, `comment` over `shadow`).
3. Without any mode setting anywhere, behaviour is unchanged: comment mode,
   writes happen exactly as before.
4. Shadow mode runs without `GITHUB_TOKEN`, owner or repo arguments, even
   when comment/label flags are present.
5. The Action accepts a `mode` input and forwards it; existing workflows
   that do not set it keep today's behaviour.
6. A recorded response with valid citations produces a context pack through
   the normal validation path, with no network and no API key.
7. A recorded response citing files outside the diff has those citations
   dropped and counted, exactly as a live provider reply would; a recorded
   reply that is not valid JSON exercises the single retry and then clean
   degradation to the deterministic report.
8. The JSON report contains the run mode and LLM provider kind; reports
   written before this iteration still deserialize.
9. `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
   `cargo test` and `cargo run -- eval fixtures/prs --mock-llm` all pass.

## Out of scope

- The shadow pilot itself and the real-provider test (need people, a key).
- Enabling comments automatically after the pilot; that stays a human call.
- Recording tooling that calls a provider and saves the reply; the guide
  documents the manual procedure instead.
- Any change to rules, severities or the Markdown report layout.
