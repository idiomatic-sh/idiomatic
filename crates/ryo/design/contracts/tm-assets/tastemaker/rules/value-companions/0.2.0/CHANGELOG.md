# value-companions

## 0.2.0

A value directory is found by its `value.rs` wherever it sits (`<concept>/<value>/value.rs`, module file `<concept>/<value>.rs`), not only under `types/`: a domain concept (`idiomatic.arch/concept@0.2.0`) keeps its values as directories of its own. The `missing-body` arm (a module file and a proof with no `value.rs`) is dropped: a module file beside a directory may be a collection's, a group's or the concept's own, so it is no value by itself; a proof with no body is still reported (`orphan-proof`). Bead ryo-fmx3.1.13.23.4.127; not in the draft (tm-entries.md 5b says only that values move to `{value}/value.rs`), needed because 0.1.0's patterns name `types/`.
