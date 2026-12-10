//! The product README's Usage, each command run and its output compared over locally staged data.

/// Stages the self-contained `packages` Cargo workspace from `tests/fixtures/replay-inputs.json`.
fn stage_packages(root: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    let raw = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/replay-inputs.json"
    ))?;
    let json: serde_json::Value = serde_json::from_str(&raw)?;
    let packages = json
        .get("packages")
        .and_then(serde_json::Value::as_object)
        .ok_or("missing packages map in replay-inputs.json")?;
    for (relative, contents) in packages {
        let target = root.join("packages").join(relative);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let body = contents
            .as_str()
            .ok_or("non-string fixture content in replay-inputs.json")?;
        std::fs::write(&target, body)?;
    }
    Ok(())
}

#[test]
fn readme() {
    let dir = tempfile::tempdir().expect("tempdir for README execution");
    stage_packages(dir.path()).expect("stage packages fixture");
    let doc = dir.path().join("usage.md");
    let examples = concat!(
        "```console\n",
        "$ ryo query run --root packages --text 'let f = select name, file, span from \"function\"; emit f subject file key(span);'\n",
        "name\tfile\tspan\tline\tcolumn\n",
        "ready\tapp/src/lib.rs\t11..50\t3\t1\n",
        "double\tapp/src/util.rs\t0..48\t1\t1\n",
        "ready\tsupport/src/lib.rs\t0..17\t1\t1\n",
        "ready\ttool/src/lib.rs\t0..17\t1\t1\n",
        "\n",
        "$ ryo query validate --text 'let f = select name, file, span from \"function\"; emit f subject file key(span);'\n",
        "ok\n",
        "relations: function\n",
        "operators: select\n",
        "\n",
        "```\n"
    );
    std::fs::write(&doc, examples).expect("write staged usage doc");
    std::env::set_current_dir(dir.path()).expect("set current dir to staged tempdir");
    let _: &trycmd::TestCases = trycmd::TestCases::new()
        .register_bin("ryo", std::path::Path::new(env!("CARGO_BIN_EXE_ryo")))
        .default_bin_name("ryo")
        .case(&doc);
}
