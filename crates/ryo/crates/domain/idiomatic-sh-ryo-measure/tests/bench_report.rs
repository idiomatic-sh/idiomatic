//! Positive and refusal cases for the measured Divan table.

#[path = "../benches/performance/report.rs"]
mod report;

/// One finite, positive N/4N pair for every required operation.
const TABLE: &str = "performance fastest │ slowest │ median │ mean
├─ bare_probe │ │ │
│  ├─ 4096 4 µs │ 5 µs │ 4.096 µs │ 4 µs
│  ╰─ 16384 16 µs │ 17 µs │ 16.384 µs │ 16 µs
├─ off_outcome │ │ │
│  ├─ 4096 4 µs │ 5 µs │ 4.096 µs │ 4 µs
│  ╰─ 16384 16 µs │ 17 µs │ 16.384 µs │ 16 µs
╰─ off_probe │ │ │
   ├─ 4096 4 µs │ 5 µs │ 4.096 µs │ 4 µs
   ╰─ 16384 16 µs │ 17 µs │ 16.384 µs │ 16 µs";

#[test]
fn paired_medians() {
    let mut output = Vec::new();
    report::write(TABLE, 4096, &mut output).expect("complete paired medians");
    let expected: String = ["bare_probe", "off_outcome", "off_probe"].map(|name| format!("{name} ns-per-element=1.000000 ns-per-element-4n=1.000000 growth-percent=0.000000\n")).concat();
    assert_eq!(output, expected.as_bytes(), "one scaled row per operation");
}

#[test]
fn incomplete_or_malformed_tables() {
    let no_final_operation = TABLE.split("╰─ off_probe").next().expect("table prefix");
    for broken in [
        String::new(),
        no_final_operation.to_owned(),
        TABLE.replacen("off_outcome", "off_probe", 1),
        TABLE.replacen("16384", "4096", 1),
        TABLE.replacen("16384", "8192", 1),
        TABLE.replacen("4.096 µs", "NaN µs", 1),
        TABLE.replacen("4.096 µs", "0 ns", 1),
        TABLE.replacen("4.096 µs", "4.096 mystery", 1),
        TABLE.replacen("4.096 µs", "", 1),
        TABLE.lines().skip(1).take(2).collect::<Vec<_>>().join("\n"),
        TABLE
            .lines()
            .take(TABLE.lines().count() - 1)
            .collect::<Vec<_>>()
            .join("\n"),
    ] {
        let mut output = Vec::new();
        let error = report::write(&broken, 4096, &mut output).expect_err("invalid benchmark table");
        assert!(output.is_empty(), "partial output after {error}");
    }
}
