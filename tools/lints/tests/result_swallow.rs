//! Native type resolution separates Result defaults from optional values.
mod support;

use std::{fs, process::Output};
use support::{NativeConsumer, assert_success, write};

fn extend_manifest(consumer: &NativeConsumer, section: &str) {
    let root = consumer.root.path();
    let path = "consumer/Cargo.toml";
    let manifest = fs::read_to_string(root.join(path)).expect("consumer manifest");
    write(root, path, &format!("{manifest}\n{section}\n"));
}

fn assert_swallow_lines(output: Output, expected: &[u64]) {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{stdout}{stderr}");
    let mut lines: Vec<_> = stdout
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|message| message["message"]["code"]["code"] == "result_swallow")
        .filter_map(|message| message["message"]["spans"][0]["line_start"].as_u64())
        .collect();
    lines.sort_unstable();
    assert_eq!(lines, expected, "{stdout}{stderr}");
}

#[test]
fn rejects_each_resolved_swallow_and_defaulted_conversion() {
    let consumer = NativeConsumer::new("result-swallow");
    assert_swallow_lines(
        consumer.check(include_str!("fixtures/result_swallow.rs")),
        &[
            7, 8, 9, 10, 11, 12, 13, 17, 18, 19, 20, 24, 25, 26, 27, 28, 32, 33, 37, 38, 39, 40,
            41, 46,
        ],
    );
}

#[test]
fn checks_production_in_library_unit_tests_under_tests() {
    let consumer = NativeConsumer::new("result-library-test");
    extend_manifest(&consumer, "[lib]\npath='tests/support/lib.rs'");
    let root = consumer.root.path();
    write(
        root,
        "consumer/tests/support/lib.rs",
        r#"#[cfg(not(test))]
compile_error!("expected a unit-test build");
pub fn production(value: Result<u32, ()>) -> u32 {
    value.unwrap_or_default()
}
#[cfg_attr(test, cfg(test))]
pub fn also_production(value: Result<u32, ()>) -> u32 {
    value.unwrap_or_default()
}
#[cfg(test)]
pub fn helper(value: Result<u32, ()>) -> u32 {
    value.unwrap_or_default()
}"#,
    );
    // Select only the unit-test build. Cargo normally omits --crate-type for --test.
    let output = support::cargo(root)
        .args([
            "dylint",
            "--lib",
            "idiomatic_lints",
            "--",
            "--package",
            "consumer",
            "--tests",
            "--config",
            "build.rustflags=['--crate-type=lib']",
            "--offline",
            "--locked",
            "--message-format=json",
        ])
        .output()
        .expect("native Dylint");
    assert_swallow_lines(output, &[4, 8]);
}

#[test]
fn checks_conditional_fixture_gate_with_fixtures_enabled() {
    let consumer = NativeConsumer::new("result-conditional-fixtures");
    extend_manifest(&consumer, "[features]\ndefault=['fixtures']\nfixtures=[]");
    assert_swallow_lines(
        consumer.check(
            r#"#[cfg_attr(feature = "fixtures", cfg(feature = "fixtures"))]
pub fn production(value: Result<u32, ()>) -> u32 {
    value.unwrap_or_default()
}
#[cfg(feature = "fixtures")]
#[cfg_attr(feature = "fixtures", inline)]
pub fn fixture(value: Result<u32, ()>) -> u32 {
    value.unwrap_or_default()
}
#[cfg(not(feature = "fixtures"))]
compile_error!("expected fixtures to be enabled");"#,
        ),
        &[3],
    );
}

#[test]
fn accepts_options_explicit_handling_telemetry_and_test_code() {
    let consumer = NativeConsumer::new("result-handling");
    for target in [
        "consumer/tests/helper.rs",
        "consumer/benches/measurement.rs",
    ] {
        write(
            consumer.root.path(),
            target,
            "pub fn helper(value: Result<u32, ()>) -> u32 { value.unwrap_or_default() }",
        );
    }
    assert_success(consumer.check_tests(include_str!("fixtures/result_handling.rs")));
}

#[test]
fn rejects_local_std_and_production_libraries_under_harness_paths() {
    for (name, path) in [
        ("std", "src/lib.rs"),
        ("ordinary", "tests/support/lib.rs"),
        ("ordinary", "benches/support/lib.rs"),
    ] {
        let consumer = NativeConsumer::new("result-library");
        write(
            consumer.root.path(),
            "consumer/Cargo.toml",
            &format!(
                "[package]\nname='consumer'\nversion='0.1.0'\nedition='2024'\n[lib]\nname='{name}'\npath='{path}'\n[dependencies]\nforeign={{path='../foreign'}}\ncontract={{path='../contract'}}\n"
            ),
        );
        write(
            consumer.root.path(),
            &format!("consumer/{path}"),
            r"
pub struct PoisonError;
impl PoisonError {
    pub fn into_inner(self) -> u32 { 42 }
}
pub fn fake(value: Result<u32, PoisonError>) -> u32 {
    value.unwrap_or_else(PoisonError::into_inner)
}",
        );
        let output = consumer.run();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            !output.status.success() && stdout.contains("Result::unwrap_or_else replaces an error"),
            "{name} {path}: {stdout}{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
