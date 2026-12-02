# Release order

`score-set` depends on the separate `score-set-macros` package from crates.io.
Both packages inherit the shared workspace version. The release workflow
publishes `score-set-macros` first, waits until that version is visible on
crates.io, then publishes `score-set`:

1. A version change to the root `Cargo.toml` on `main` starts the release
   workflow. The workflow tests the workspace and publishes the matching macro
   crate.
2. After the macro crate is available, the release workflow publishes the root
   `score-set` package and creates the version tag.
3. A manually dispatched dry run validates both packages in the same order.

The workflow uses the repository's `CRATES_IO_TOKEN` Actions secret. The publish
script skips a package version that is already present on crates.io, so retrying
the release after a partial publish is safe. Ordinary development commits that
do not change the root `Cargo.toml` do not start a release.
