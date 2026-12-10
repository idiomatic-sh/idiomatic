//! Conformance integration test: verifies all 12 catalog relations against `expected.rs`,
//! full catalog coverage, and every pinned HTML fixture file.

/// Test support owned by this provider.
mod support;

fn main() {
    assert_eq!(
        support::run(
            "conformance",
            support::ManifestDir(env!("CARGO_MANIFEST_DIR"))
        ),
        Ok(()),
        "conformance checks must pass"
    );
}
