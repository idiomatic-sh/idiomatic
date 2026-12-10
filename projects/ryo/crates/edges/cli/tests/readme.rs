//! The product README's Usage, each command run and its output compared.

#[test]
fn readme() {
    let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let product_root = manifest_dir
        .join("../../..")
        .canonicalize()
        .expect("canonicalize projects/ryo product root");
    std::env::set_current_dir(&product_root).expect("set current dir to projects/ryo");
    let _: &trycmd::TestCases = trycmd::TestCases::new()
        .register_bin("ryo", std::path::Path::new(env!("CARGO_BIN_EXE_ryo")))
        .default_bin_name("ryo")
        .case(manifest_dir.join("../../../README.md"));
}
