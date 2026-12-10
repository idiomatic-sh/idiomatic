//! Instrumentation points integration test: verifies every CSS point is entered and left in strict LIFO pairs.

/// Test support owned by this provider.
mod support;

#[test]
fn css_enters_every_point() {
    assert_eq!(
        support::run("points", support::ManifestDir(env!("CARGO_MANIFEST_DIR"))),
        Ok(()),
        "instrumentation point checks must pass"
    );
}
