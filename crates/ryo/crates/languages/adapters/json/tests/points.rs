//! Instrumentation points integration test: verifies every `JsonPoint` is entered and left in
//! LIFO pairs.

/// Test support owned by this provider.
mod support;

#[test]
fn json_enters_every_point() {
    assert_eq!(
        support::run("points", support::ManifestDir(env!("CARGO_MANIFEST_DIR"))),
        Ok(()),
        "instrumentation point checks must pass"
    );
}
