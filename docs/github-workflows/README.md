# GitHub workflows pending activation

The Muse GitHub App integration used to publish this repository cannot write
files under `.github/workflows/` (GitHub returns
`403 Resource not accessible by integration` when creating the tree), even
with the repository owner's authorisation. The workflow definitions therefore
live here until the owner moves them into place:

- `ci.yml` → `.github/workflows/ci.yml`
- `release.yml` → `.github/workflows/release.yml`

Moving them can be done in the GitHub web editor or from a local clone with
normal push credentials. Once moved, CI runs fmt, clippy, tests and the
evaluation fixtures on pushes and pull requests, and tagging `v0.1.0`
publishes the release binary the composite Action downloads.
