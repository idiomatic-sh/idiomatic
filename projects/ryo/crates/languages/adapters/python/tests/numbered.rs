//! The numbered row of the language contract: the linked provider hands out a numbered visit, and
//! a Python file read through it is lent as a numbered tree.

/// Test support owned by this provider.
mod support;

#[test]
fn a_python_file_is_lent_numbered() {
    assert_eq!(
        support::run("numbered", support::ManifestDir(env!("CARGO_MANIFEST_DIR"))),
        Ok(()),
        "numbered visit checks must pass"
    );
}
