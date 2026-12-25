# 001 — Suggested reviewers from CODEOWNERS

## Why

Code review is slow partly because the right reviewer arrives late: nobody
is explicitly asked, or the wrong person is. Repositories that already
maintain a `CODEOWNERS` file have declared who owns what; PR Preflight can
turn that declaration plus the diff into a short, evidence-backed reviewer
suggestion inside the summary report, so the author knows whom to ask
before a human starts reading.

This is the first post-MVP iteration and the first one run through Spec
Kit (constitution principle IV).

## What

When `analyze` runs on a repository that has a `CODEOWNERS` file, the
report gains a **Suggested reviewers** section: the owners of the changed
files, ranked, each with the changed paths they cover. The same data is
available as a structured field in the JSON report.

Behaviour, from the user's point of view:

- `CODEOWNERS` is looked up where GitHub looks: repository root, then
  `.github/`, then `docs/`. The first one found wins.
- Ownership follows GitHub semantics: for each changed file, the **last**
  matching pattern in the file decides its owners. A pattern may name
  users (`@alice`), teams (`@org/team`) or emails.
- Patterns behave as repository maintainers expect from `CODEOWNERS`:
  a leading `/` anchors to the repository root, a pattern without a slash
  matches at any depth, a trailing `/` means a directory and everything
  under it, `*` stays within one path segment and `**` crosses segments.
- Owners are aggregated across the whole diff and ranked by how many
  changed files they cover (most first), ties broken alphabetically, so
  the output is deterministic for a given diff.
- The PR author is never suggested as their own reviewer.
- The suggestion is capped (default 3) so it stays a short list, and
  specific owners can be excluded by configuration. The whole feature can
  be disabled by configuration.
- If there is no `CODEOWNERS`, or no changed file has an owner, the
  report is exactly as before: no empty section, no noise.
- The tool only *suggests*. It never requests a review, assigns anyone,
  or writes anything to GitHub for this feature (constitution III,
  read-only and low noise).

## User stories

1. As a PR author, I see in the preflight comment whom to ask for review,
   with the files each person owns, instead of guessing or waiting.
2. As a maintainer, I keep one source of truth (`CODEOWNERS`, which
   GitHub already uses) and get routing suggestions for free, without
   maintaining a second configuration.
3. As a team lead, I can cap the list and exclude bots or people on
   leave, or turn suggestions off entirely, from `.pr-preflight.yml`.
4. As a consumer of the JSON report, I get the suggestions as structured
   data I can feed into my own automation.

## Acceptance criteria

- [x] A repo with `CODEOWNERS` at root, `.github/` or `docs/` (in that
      precedence) produces suggestions; a repo without one produces a
      report identical in structure to today's.
- [x] Last matching pattern wins per file, including a pattern with no
      owners clearing earlier ownership.
- [x] Glob semantics: anchored (`/docs/**`), basename at any depth
      (`*.md`), `*` within a segment, `**` across segments, directory
      patterns (`terraform/`, `/build/`), exact paths.
- [x] Ranking is by covered-file count descending, then owner name;
      the configured cap and exclusion list are honoured; the PR author
      is excluded even if they own files.
- [x] `reviewers.enabled`, `reviewers.max` and `reviewers.exclude` in
      `.pr-preflight.yml` are validated by `config check`; invalid values
      fail with a clear message.
- [x] Markdown report shows the section only when there is at least one
      suggestion; JSON always carries the structured field.
- [x] No GitHub write is added; analysis stays read-only for this
      feature.
- [x] fmt, clippy `-D warnings`, tests and eval are green
      (constitution V).

## Out of scope

- Requesting reviews or assigning via the GitHub API (needs a GitHub App
  and trust the tool has not earned yet; see design backlog).
- Suggesting reviewers from git history/blame or past review activity.
- Validating that named users/teams exist on GitHub.
- `CODEOWNERS` syntax GitHub itself does not support (negation with `!`,
  character classes, escaped spaces).
