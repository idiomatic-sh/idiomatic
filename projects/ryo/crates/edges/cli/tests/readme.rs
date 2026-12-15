//! The product README's Usage, each command run and its output compared.
use std::path::Path;
use trycmd::TestCases;

#[test]
fn readme() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let product_root = manifest_dir
        .join("../../..")
        .canonicalize()
        .expect("canonicalize projects/ryo product root");
    std::env::set_current_dir(&product_root).expect("set current dir to projects/ryo");
    let _: &TestCases = TestCases::new()
        .register_bin("ryo", Path::new(env!("CARGO_BIN_EXE_ryo")))
        .default_bin_name("ryo")
        .case(manifest_dir.join("../../../README.md"));
}
