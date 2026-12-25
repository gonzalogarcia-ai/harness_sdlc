# GitHub workflows

The active workflow definitions are:

- [CI](../../.github/workflows/ci.yml) runs fmt, clippy, tests and evaluation
  fixtures on pushes to `main` and pull requests.
- [Release](../../.github/workflows/release.yml) builds and publishes the
  Linux release binary and its SHA-256 checksum when a `v*` tag is pushed.

The composite Action requires a published release; pushing the `v0.1.0` tag
will publish the binary it downloads.
