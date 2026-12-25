# Shadow mode pilot and recorded LLM responses

Shadow mode runs the full PR Preflight analysis and produces the report
(Markdown, JSON, step summary, artefacts) while guaranteeing **zero GitHub
writes**: no summary comment is created or updated and no labels are
applied. It exists to measure precision on real PRs before anyone on the
team sees a comment (issue #5, PF-25).

## Turning it on

Three ways, in increasing precedence:

1. Configuration (`.pr-preflight.yml`):

   ```yaml
   version: 1
   mode: shadow
   ```

2. CLI flag, overriding configuration in both directions:

   ```bash
   pr-preflight analyze --repo . --base main --mode shadow \
     --post-comment --apply-labels
   ```

   The write flags may stay in place: in shadow mode they plan no writes,
   the run logs `shadow mode: report only, GitHub writes skipped`, and no
   `GITHUB_TOKEN`, `--github-owner` or `--github-repo` is required.

3. GitHub Action input:

   ```yaml
   # .github/workflows/pr-preflight.yml in the repository under pilot
   name: PR Preflight (shadow)
   on:
     pull_request:
       types: [opened, synchronize, reopened, ready_for_review]
   permissions:
     contents: read
     pull-requests: read   # read is enough while shadowing
   jobs:
     preflight:
       runs-on: ubuntu-latest
       steps:
         - uses: actions/checkout@v4
           with:
             fetch-depth: 0
         - uses: gonzalogarcia-ai/harness_sdlc@v0.1.0
           with:
             github-token: ${{ secrets.GITHUB_TOKEN }}
             mode: shadow
             # Optional, as usual: llm-api-key / llm-model enable the
             # context pack; without them the deterministic report runs.
   ```

   Note: in shadow mode the tool makes no GitHub calls at all, so the
   `preflight:skip` label is not consulted — every PR is analysed, nothing
   is written. That is deliberate: the pilot wants data on all PRs, and
   the guarantee does not depend on a token.

Every JSON report records how it was produced under `run`:
`{"mode": "shadow", "llm_provider": "http"}` (`none`, `mock`, `recorded`
or `http`), so pilot data can be sliced by mode and provider.

## What to collect for two weeks

Keep it light — a spreadsheet or a folder of the JSON artefacts plus one
line per PR is enough:

- PR link, size (lines/files), areas touched — from the JSON report.
- Findings shown: which rule IDs fired, and for each, **would it have
  helped, been noise, or been wrong?** Judge as the reviewer, ideally
  within a day of the PR merging.
- Context pack (if the LLM is on): intent correct? reading order useful?
  any risk that was real? Invalid citations are already dropped before
  the report; note only what a reviewer would have seen.
- Anything a human reviewer caught that Preflight missed and a
  deterministic rule could plausibly catch.
- Runtime and failures: workflow duration, degraded runs (`llm_status`
  in the JSON), crashes.

Aim for at least 15–20 PRs across sizes and areas before concluding;
fewer is fine if the signal is unanimous.

## Exit criteria for enabling comments

Enable `mode: comment` (and `pull-requests: write`) when all hold:

- No finding class is mostly noise: per rule, at least roughly two thirds
  of firings judged "helped" or "fair", and every "wrong" has a fix
  (threshold, suppression or rule change) already landed or scheduled.
- Zero shadow runs failed for tool reasons in the last week (LLM
  degradation to the deterministic report is acceptable, crashes are not).
- At least two reviewers who saw shadow reports say the comment would
  have saved them time, and nobody says it would have annoyed them.
- The team agrees where the comment lives and that `preflight:skip`
  opts a PR out.

If a rule fails the bar, tune or disable it in `.pr-preflight.yml` and
shadow one more week rather than launching noisy. A false positive costs
more trust than a missed nit (constitution, principle III).

## Recorded LLM responses

The context-pack path can be rehearsed without a provider, key or network
by replaying a recorded reply:

```bash
pr-preflight analyze --repo . --base main \
  --llm-recorded fixtures/llm/recorded-context-pack.json
# or: PREFLIGHT_LLM_RECORDED_FILE=fixtures/llm/recorded-context-pack.json
```

The file holds either one raw model reply (the exact JSON text a model
returned) or a JSON array of replies consumed in order — strings, or
objects — so the retry path can be rehearsed too (first reply rejected,
second accepted). When replies run out, the last one repeats. Recorded
text goes through the same parsing, citation validation, single retry and
clean degradation as a live reply; the JSON report shows
`"llm_provider": "recorded"`.

The shipped fixture cites `src/cli.rs`, `src/config.rs` and
`src/github.rs`, so replay it against a diff touching those files;
citations to files outside the diff are dropped and counted, exactly as
with a real provider.

### Recording a real provider response later

When a real provider is first used (issue #4), turn that run into a
permanent regression fixture:

1. Pick a representative PR and run with `--llm` once, keeping the raw
   reply: call the provider with the same prompt the tool builds, or
   temporarily log the reply body locally. Never commit the API key, the
   prompt (it contains the diff) or any secret the redaction missed.
2. Save the reply text verbatim as e.g.
   `fixtures/llm/recorded-<provider>-<date>.json`. If the first reply was
   rejected and the retry accepted, save both as a JSON array of two
   strings, in order.
3. Replay it with `--llm-recorded` against the same diff and confirm the
   context pack and `llm_status` match the live run.
4. Note the provider, model and date in the commit message — not in the
   fixture, which must stay byte-identical to what the model returned.
