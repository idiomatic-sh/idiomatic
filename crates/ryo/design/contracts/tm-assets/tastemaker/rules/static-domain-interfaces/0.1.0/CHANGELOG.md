# static-domain-interfaces

## 0.1.0

New. A trait declared in an `interface.rs` of a domain package (one whose manifest names one of `domain-packages`) is never written as a bound of a `dyn` type, unless `dyn-allowed` lists its canonical path `<library>::<Trait>`. Seen: a qualified path (`ryo_table::Tables`, `ryo_table::tables::interface::Tables`), a name a `use` of the file brings in (renamed too), and, inside the domain package, a bare, `crate::`, `super::` or `self::` name. The entry includes the manifests as well as the Rust files, because which package is a domain one, and its library name, is read from them (`file-package`, the manifest's `name` entries in snake case). Scenarios: `generic-parameter`, `allowed-sink`, `allowed-sink-imported`, `other-traits-as-dyn`, `same-name-in-another-package` (pass); `arc-dyn-qualified`, `box-dyn-imported`, `ref-dyn-renamed-import`, `dyn-among-bounds`, `inside-the-domain-package` (refused).

Draft change (bead ryo-fmx3.1.13.23.4.127, against tm-entries.md 5c): the entry's `include` gains `crates/**/Cargo.toml`; with only `*.rs` included the rule cannot see which package a file belongs to or the domain packages' library names.

Entry change found on the stub workspace (bead ryo-fmx3.1.13.23.4.127): the drafted entry's `dyn-allowed = ["ryo_table::TableFill"]` refuses the language crate's six `&mut dyn ryo_relations::RowWriter` (project rows), which the owner kept on 28 Nov ("keep `dyn RowWriter`", outbound/language summary decision 6, gated at +0.5% CPU); the entry lists `ryo_relations::RowWriter` too.
