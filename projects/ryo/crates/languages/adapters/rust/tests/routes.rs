//! The routes row of the language contract: over every fixture sample, the walk's rows equal the rows frozen in `tests/frozen/` (with `Mention` renamed to `mention`).

/// Test support owned by this provider.
mod support;

fn main() {
    assert_eq!(
        support::run("routes", support::ManifestDir(env!("CARGO_MANIFEST_DIR"))),
        Ok(()),
        "frozen routes checks must pass"
    );
}
