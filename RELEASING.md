# Release order

`score-set` depends on the separate `score-set-macros` package from crates.io.
Both packages inherit the shared workspace version. Publish that matching macro
version first, then publish the main crate so the dependency is available when
crates.io validates `score-set`:

1. Run formatting, checks, tests, doctests, and package verification for both
   workspace packages.
2. Publish `score-set-macros` with `cargo publish -p score-set-macros`.
3. Wait until that version is available from the crates.io index.
4. Publish `score-set` with `cargo publish -p score-set`.

Publishing is a manual release action. Do not publish either package as part of
ordinary CI or a development commit.
