## 0.5.1

Wire `idiomatic.arch/crate-publish-metadata@0.1.0` to enforce crates.io manifest metadata limits on all publishable workspace crates at PR time.

## 0.5.0

Pass the library boundary to distribution-tools. Keep distribution wiring checks for every product.

## 0.4.3

Use distribution-tools 0.3.1 to require smoke in workspace-tests.

## 0.4.2

Use `file-length@0.4.1` for Tastemaker 0.3.0.

## 0.4.1

- Pin tm 0.1.4-compatible child spec and rule versions.

# idiomatic-project 0.4.0

- Upgrade to `test-only-features@0.3.0` enforcing `["*/fixtures"]` structurally across all crates, removing the `test-only-features` manual list parameter.
- Remove the obsolete `public-roots` parameter (superseded by structural `test-imports@0.2.0`).
- Fold `idiomatic.arch/test-directory-layout@0.2.0` directly into `idiomatic-project`.

# idiomatic-project 0.3.13

Pin `file-length@0.4.0`, `closed-test-targets@0.1.0`, `markdown-paths-exist@0.1.0`, `replay-corpus-matrix@0.1.0`, `no-throwaway-replay-calls@0.1.0`, `dhat-leak-and-scale@0.1.0`, `no-fixtures-feature@0.1.0`, and `test-only-features@0.2.0`.
