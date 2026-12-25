# Evaluation

`pr-preflight eval <path>` replays annotated fixture PRs through the rules
(and, with `--mock-llm`, each fixture's canned context pack through citation
validation) and reports per-fixture precision/recall, aggregates, and a
per-rule TP/FP/FN table. `pr-preflight eval <path> --check` validates a
fixture set without running anything; `eval` itself refuses an invalid set,
so metrics are never published over corrupt annotations.

The twelve fixtures in `fixtures/prs/` are synthetic smoke tests: every rule
fires in at least one, several are clean cases where rules must stay silent,
and the resulting precision/recall of 1.00 says the harness works — nothing
about real PRs. The meaningful dataset is 20–30 real, annotated PRs (PF-21);
this guide is everything needed to build it and to use it for threshold
tuning (PF-23).

## Building the real dataset

### Selecting PRs

Aim for 20–30 merged PRs that resemble what the tool will see in the team:

- **Mix sizes:** a few large, mostly typical, a few tiny. Only large PRs
  would make PF001 look better than it is.
- **Mix areas:** backend, frontend, infra, docs-only, dependency bumps.
- **Include boring PRs** where the correct output is silence. A dataset of
  only problematic PRs cannot measure false positives, and false positives
  are what kill trust in a pre-review tool.
- **Include PRs that hurt in review** (slow, many rounds, a risk caught
  late): those test whether findings and the context pack would have helped.
- Prefer PRs whose review outcome you know, so annotation is grounded in
  what actually mattered, not in hindsight taste.

### Anonymization checklist

Real fixtures stay out of git (see below), but anonymize anyway — the dataset
may be shared for portfolio or team discussion later, and a fixture must
never become a secret leak:

- [ ] People: author/reviewer names and handles → role labels (`author`,
      `reviewer-1`) or removed.
- [ ] Organisation and repository names, internal project codenames.
- [ ] Secrets and credentials in patches: replace values with
      `REDACTED`-style placeholders of similar shape; never copy a real
      token, key, password or connection string into a fixture. If the PR
      genuinely added a secret, keep the *shape* so PF401 still fires, with
      an invented value.
- [ ] Internal URLs, hostnames, IP ranges, bucket/account identifiers.
- [ ] Ticket IDs, customer names, and anything identifying a client.
- [ ] PR numbers/titles that identify the work; keep a generic title that
      preserves intent ("Upgrade provider", not the internal codename).
- [ ] File paths: keep the structure (rules classify by path) but rename
      components that identify internal systems.

### Annotation format

One JSON file per PR. The fields that matter:

- `expected_rule_ids` — **the ground truth**: rules a human says *should*
  fire on this PR, judged before looking at what the tool outputs. Annotate
  blind where possible; labelling after seeing findings inflates precision.
- `confirmed_rule_ids` — optional subset of `expected_rule_ids` that a
  reviewer confirmed as true positives in the real review. Used for
  per-fixture precision when present.
- `utility_score` — 1–5: would the context pack have shortened this review?
  5 = anticipated the important comments, 1 = noise.
- `notes` — why these expectations; what the real review stumbled on.
- `mock_context_pack` — optional canned LLM reply for `--mock-llm` citation
  validation; omit it for real fixtures unless testing citation handling.

Unknown fields are rejected, expectations must use known rule IDs, fixture
names must be unique, and every patch must belong to a listed changed file.
Run `--check` after adding fixtures; it reports every problem per file.

### Where private fixtures live

```text
fixtures/
  prs/          # synthetic, committed
  private/      # real dataset, gitignored — never committed
    01-....json
    02-....json
```

`fixtures/private/` is in `.gitignore`. Run the harness against it directly:

```bash
pr-preflight eval fixtures/private --check
pr-preflight eval fixtures/private --mock-llm
```

### Fixture template

Copy, rename, anonymize, annotate:

```json
{
  "name": "short-unique-slug",
  "pr": {
    "title": "Generic title preserving intent",
    "body": "What the PR claimed to do, anonymized."
  },
  "files": [
    { "path": "src/orders/pricing.py", "status": "modified", "additions": 40, "deletions": 10 },
    { "path": "tests/test_pricing.py", "status": "modified", "additions": 25, "deletions": 0 }
  ],
  "patches": {
    "src/orders/pricing.py": "@@ -1,3 +1,4 @@\n+DISCOUNT = 0.2\n"
  },
  "expected_rule_ids": ["PF101", "PF102"],
  "confirmed_rule_ids": ["PF101"],
  "utility_score": 4.0,
  "notes": "Reviewer asked for docs; changelog not kept by this repo, PF102 is noise here."
}
```

Only the added lines of each patch matter to the rules; keep patches to the
lines that carry signal instead of copying whole diffs.

## Reading the metrics for PF-23

The per-rule table is the tuning instrument; the means are a smoke alarm.

- **Precision** = TP / (TP + FP): when the rule fires, how often is it right?
  Low precision = noise. For `Risk` rules (PF301, PF302, PF401) the design
  target is ≥ 0.80; below that, narrow the pattern or demote severity before
  anything else — a false alarm on a security rule teaches people to ignore
  all of them.
- **Recall** = TP / (TP + FN): of the PRs where it should fire, how often
  does it? Low recall with high precision means the rule is safe to widen
  (broader patterns, lower thresholds).
- **`n/a`** means the dataset contains no signal for that ratio (rule never
  fired, or never expected). It is a coverage gap in the dataset, not a
  score: add fixtures before drawing conclusions about that rule.
- **Small counts lie.** With 20–30 PRs, one fixture swings a rule's
  precision by several points. Change one threshold at a time, re-run, and
  prefer changes that move a rule across a decision boundary (e.g. precision
  from 0.6 to 0.85) over cosmetic nudges.
- **Deleting a rule is a valid outcome.** If a rule's precision stays low
  after one narrowing attempt, or its findings never change reviewer
  behaviour, PF-23 says remove the noisiest rule rather than keep it for
  coverage theatre.
- Compare runs in JSON (`--format json` includes `rule_metrics`) so tuning
  decisions are diffable between versions.

## Findings from the synthetic set

- Fixture `11-terraform-safe` confirms removed lines never fire Terraform
  rules: deleting `0.0.0.0/0` stays silent, as designed.
- PF101 does not require docs for frontend changes under the default config
  (fixture `12-frontend-no-changelog` isolates PF102). Whether frontend
  should require docs is a config decision for the real dataset, not a bug.
- No rule misfired against its fixture expectations in this iteration; no
  thresholds were retuned. That judgement waits for PF-21 data.
