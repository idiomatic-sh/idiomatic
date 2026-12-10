//! The routes row of the language contract: over every fixture sample, the walk's rows, adapter trees, completeness, and metadata equal the digests frozen in `tests/frozen/`.

/// Test support owned by this provider.
mod support;

fn main() {
    assert_eq!(
        support::run("routes", support::ManifestDir(env!("CARGO_MANIFEST_DIR"))),
        Ok(()),
        "frozen routes checks must pass"
    );
}
