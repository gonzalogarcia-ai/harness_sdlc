# 003 — Tasks

- [x] T1. Spec, plan and tasks committed before code.
- [x] T2. `Mode`, `LlmProviderKind` and `RunMetadata` in the model;
      additive `run` field on `Report` with backwards-compatible defaults.
- [x] T3. `mode` in configuration (default `comment`), `--mode` CLI flag
      overriding it, `resolve_mode` helper.
- [x] T4. Shadow execution: no GitHub client, no token/owner/repo
      required, clear skip log; `planned_github_writes` as the single
      source of truth for writes.
- [x] T5. `mode` input on the composite Action, forwarded as `--mode`.
- [x] T6. `RecordedLlmClient` replaying a local file (single reply or JSON
      array of replies), `--llm-recorded` flag and
      `PREFLIGHT_LLM_RECORDED_FILE` fallback, no API key required.
- [x] T7. Recorded-response fixture under `fixtures/llm/`.
- [x] T8. Run metadata filled in `analyze` (mode + provider kind).
- [x] T9. Tests: shadow plans zero writes, comment mode unchanged, flag
      overrides config both ways, shadow runs end to end without GitHub
      credentials, recorded valid citations accepted, invalid citations
      dropped and counted, invalid JSON retries then degrades, run
      metadata present and old JSON still deserializes.
- [x] T10. `docs/shadow-mode.md` pilot and recording guide.
- [x] T11. Verify: fmt, clippy `-D warnings`, tests, eval with mock LLM.
