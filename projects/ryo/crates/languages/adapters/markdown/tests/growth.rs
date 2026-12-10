//! Linear growth integration test: verifies element and row counts scale linearly at N and 4N.

/// Test support owned by this provider.
mod support;

#[test]
fn growth_harness_holds() {
    assert_eq!(
        support::run("growth", support::ManifestDir(env!("CARGO_MANIFEST_DIR"))),
        Ok(()),
        "growth checks must pass"
    );
}
