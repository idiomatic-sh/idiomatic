//! The conformance row of the language contract: every relation the language answers `Reads` is
//! shown by a fixture and written as expected, every other relation reports its exact coverage
//! verdict, and every pinned suite and corpus file is walked cleanly.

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
