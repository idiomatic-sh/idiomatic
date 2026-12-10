//! Frozen routes integration test: verifies every relation row count, digest, adapter digest,
//! completeness verdict, and metadata line in `tests/frozen/`.

/// Test support owned by this provider.
mod support;

fn main() {
    assert_eq!(
        support::run("routes", support::ManifestDir(env!("CARGO_MANIFEST_DIR"))),
        Ok(()),
        "frozen route checks must pass"
    );
}
