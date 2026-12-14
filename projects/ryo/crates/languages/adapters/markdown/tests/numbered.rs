//! Checks numbered Markdown walks with ordinary and custom registration.

/// Test support owned by this provider.
mod support;

fn main() {
    assert_eq!(
        support::run("numbered", support::ManifestDir(env!("CARGO_MANIFEST_DIR"))),
        Ok(()),
        "numbered checks must pass"
    );
}
