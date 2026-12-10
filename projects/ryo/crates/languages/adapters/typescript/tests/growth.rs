//! Linear growth integration test over generated TypeScript modules of size N and 4N.

/// Test support owned by this provider.
mod support;

#[test]
fn growth_harness_holds() {
    assert_eq!(
        support::run("growth", support::ManifestDir(env!("CARGO_MANIFEST_DIR"))),
        Ok(()),
        "growth harness checks must pass"
    );
}
