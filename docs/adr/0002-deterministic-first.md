# ADR 0002 — Deterministic first, LLM second

Status: accepted, December 2026.

## Decision

Everything checkable by rules is checked by rules. The LLM only summarises,
groups and orders; it never decides whether something passes or fails, and
the deterministic report is complete and useful without it.

The context pack is validated before publication: schema, length limits and
every cited file path checked against the real diff. Invented citations are
dropped, there is one retry with the validation error as feedback, and any
failure degrades cleanly to the deterministic report.

## Consequences

- Fork PRs without secrets still get the full deterministic report.
- The tool differentiates from line-by-line AI reviewers by preparing the
  review instead of competing with it.
- Evaluation can measure rule precision separately from context-pack utility.
