//! Checks ordinary and custom registration with a numbered walk over an HTML file.

/// Test support owned by this provider.
mod support;

fn main() {
    assert_eq!(
        support::run("numbered", support::ManifestDir(env!("CARGO_MANIFEST_DIR"))),
        Ok(()),
        "numbered walk checks must pass"
    );
}
