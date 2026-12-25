# Spec Kit workflow

This project uses [Spec Kit](https://github.com/github/spec-kit) from the
first post-MVP iteration on. The MVP itself was built from
`docs/design-and-backlog.md`; everything after `v0.1.0` goes through specs.

## Layout

- `.specify/memory/constitution.md` — the project constitution: principles
  every spec and plan must satisfy.
- `specs/NNN-feature-name/spec.md` — what the iteration delivers and why,
  written without implementation detail. Includes acceptance criteria.
- `specs/NNN-feature-name/plan.md` — how it will be built: modules touched,
  constitution check, risks and alternatives considered.
- `specs/NNN-feature-name/tasks.md` — ordered tasks, each independently
  verifiable, checked off as they land.

If you install the Spec Kit CLI (`specify`), its `/speckit.constitution`,
`/speckit.specify`, `/speckit.plan` and `/speckit.tasks` commands operate on
exactly this layout. The files are plain Markdown, so the workflow also works
without the CLI.

## Iteration system

Iterations are prepared locally, possibly in parallel on separate branches
(`iter/NN-name`, one git worktree each), as small commits with fmt, clippy,
tests and eval green. They are presented for review **one at a time**; only
the approved iteration is pushed, as a single block. Requested changes are
fixed on that iteration's branch and later branches are rebased before they
are presented.
