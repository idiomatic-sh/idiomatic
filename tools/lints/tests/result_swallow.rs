//! Native type resolution separates Result defaults from optional values.
mod support;

use support::{NativeConsumer, assert_success, write};

#[test]
fn rejects_each_resolved_swallow_and_defaulted_conversion() {
    let consumer = NativeConsumer::new("result-swallow");
    let output = consumer.check(include_str!("fixtures/result_swallow.rs"));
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
    assert_eq!(
        lines,
        [
            7, 8, 9, 10, 11, 12, 13, 17, 18, 19, 20, 24, 25, 26, 27, 28, 33
        ],
        "{stdout}{stderr}"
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
