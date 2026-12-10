//! The conformance row of the language contract: each answer the language gives for the catalog is held to its fixtures.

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
