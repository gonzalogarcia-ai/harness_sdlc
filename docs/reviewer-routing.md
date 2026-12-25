# Suggested reviewers from CODEOWNERS

Spec: `specs/001-reviewer-routing/`

When the analysed repository has a `CODEOWNERS` file, `analyze` adds a
**Suggested reviewers** section to the report: the owners of the changed
files, ranked by how many changed files each one covers (ties broken
alphabetically), with the paths each owner covers. The JSON report
carries the same data in the `suggested_reviewers` field.

It is a suggestion only. PR Preflight never requests a review, assigns
anyone, or writes anything to GitHub for this feature.

## Where CODEOWNERS is read from

GitHub's lookup order, first match wins:

1. `CODEOWNERS` at the repository root
2. `.github/CODEOWNERS`
3. `docs/CODEOWNERS`

The file is read from the `--repo` checkout (in CI, the PR head). Known
limitation: GitHub itself uses the base branch version when requesting
reviews, so a PR that edits `CODEOWNERS` routes by its own new rules
here. Reading the base-ref version is a possible future fix.

## Pattern semantics

GitHub semantics: for each changed file, the **last** matching pattern
wins. A pattern with no owners clears ownership from earlier patterns.
Owners may be `@user`, `@org/team` or an email address. Comments and
blank lines are ignored.

- `/docs/guide.md` — anchored to the repository root. Any pattern with a
  slash in the middle is anchored too.
- `*.md`, `Makefile` — no slash: matches the basename at any depth.
- `terraform/`, `/build/` — directory patterns: everything under the
  directory. Without a leading slash, the directory may be at any depth.
- `docs/*` — `*` stays within one path segment, so this does not match
  `docs/nested/guide.md`.
- `docs/**`, `**/*.tf`, `src/**/test_*.py` — `**` crosses segments
  (including zero).
- `/build` — a literal pattern naming a directory covers its contents.

Not supported (GitHub does not support them in `CODEOWNERS` either):
negation with `!`, character classes `[...]`, escaped spaces. Matching
is case-sensitive.

## Configuration

In `.pr-preflight.yml` (validated by `config check`):

```yaml
reviewers:
  enabled: true   # default true; false turns suggestions off
  max: 3          # default 3; maximum reviewers suggested
  exclude:        # owners never suggested (bots, people on leave…)
    - "@dependabot"
    - "org/legacy-team"
```

The PR author (`--pr-author`) is always excluded from their own
suggestions. Exclusion matching ignores a leading `@` and case.

If there is no `CODEOWNERS`, or no changed file has an owner, the
Markdown section is omitted entirely and `suggested_reviewers` is an
empty list in JSON. An unreadable `CODEOWNERS` degrades to a report
warning instead of failing the analysis.

See `examples/CODEOWNERS` for a starting point.
