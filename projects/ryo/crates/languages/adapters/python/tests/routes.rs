//! Frozen-routes verification for `ryo_python`: compares every catalog relation, `indent-region`,
//! completeness verdict, node-table projection, token word, language metadata line, and spelled-kind
//! coverage against the frozen records in `tests/frozen/` and `tests/fixtures/unreachable_kinds.tsv`.

/// Test support owned by this provider.
mod support;

fn main() {
    support::run("routes", None, env!("CARGO_MANIFEST_DIR"));
}
