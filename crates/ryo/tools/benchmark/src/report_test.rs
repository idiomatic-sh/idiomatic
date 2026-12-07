//! Acceptance cases for the paired measurement report.
use crate::report::write;
/// The measurement operations present in a complete run.
const TABLE_OPERATIONS: [&str; 9] = [
    "shape/from",
    "shape/columns",
    "shape/clone",
    "word_map/new",
    "word_map/own",
    "word_map/run_word",
    "column_index/build",
    "column_index/get",
    "inline_key/of",
];

#[test]
fn paired_and_invalid_measurements() {
    use std::fmt::Write as _;

    let mut table = String::new();
    let mut expected = String::new();
    for name in TABLE_OPERATIONS {
        writeln!(table, "├─ {name} │ │ │\n│  ├─ 256 4 µs │ 5 µs │ 256 ns │ 4 µs\n│  ╰─ 1024 16 µs │ 17 µs │ 1.024 µs │ 16 µs").expect("sample rows");
        writeln!(
            expected,
            "{name} ns-per-element=1.000000 ns-per-element-4n=1.000000 growth-percent=0.000000"
        )
        .expect("scaled row");
    }
    let mut output = Vec::new();
    write(&TABLE_OPERATIONS, &table, 256, &mut output).expect("complete paired medians");
    assert_eq!(output, expected.as_bytes());
    for broken in [
        table.lines().skip(3).collect::<Vec<_>>().join("\n"),
        table.replacen("shape/from", "shape/columns", 1),
        table.replacen("1024", "256", 1),
        table.replacen("1024", "512", 1),
        table.replacen("256 ns", "NaN ns", 1),
        table.replacen("256 ns", "0 ns", 1),
    ] {
        let mut partial = Vec::new();
        let error = write(&TABLE_OPERATIONS, &broken, 256, &mut partial)
            .expect_err("invalid benchmark table");
        assert!(partial.is_empty(), "partial summary after {error}");
    }
}
#[test]
fn paired_measure_probes_and_invalid_measurements() {
    const OPERATIONS: [&str; 3] = ["bare_probe", "off_outcome", "off_probe"];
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

    let mut output = Vec::new();
    write(&OPERATIONS, TABLE, 4096, &mut output).expect("complete paired medians");
    let expected: String = ["bare_probe", "off_outcome", "off_probe"].map(|name| format!("{name} ns-per-element=1.000000 ns-per-element-4n=1.000000 growth-percent=0.000000\n")).concat();
    assert_eq!(output, expected.as_bytes(), "one scaled row per operation");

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
        let mut partial = Vec::new();
        let error =
            write(&OPERATIONS, &broken, 4096, &mut partial).expect_err("invalid benchmark table");
        assert!(partial.is_empty(), "partial output after {error}");
    }
}

/// Build a two-size Divan table with independently controlled medians.
fn table(name: &str, small: u64, large: u64) -> String {
    format!(
        "├─ {name} │ │\n│  ├─ 256 x │ y │ {small} ns │ mean │ 31 │ 31\n│  ╰─ 1024 x │ y │ {large} ns │ mean │ 31 │ 31"
    )
}

#[test]
fn compares_every_subject_and_size_under_both_arm_orders() {
    use std::cell::RefCell;

    let baseline = table("scan", 256, 1024);
    let arms = RefCell::new(String::new());
    let mut result = Vec::new();
    crate::report::compare(
        &["scan"],
        256,
        |samples| {
            assert_eq!(samples, 31);
            arms.borrow_mut().push('R');
            Ok(baseline.clone())
        },
        |samples| {
            assert_eq!(samples, 31);
            arms.borrow_mut().push('C');
            Ok(baseline.clone())
        },
        &mut result,
    )
    .expect("matched reference");
    assert_eq!(*arms.borrow(), "RCCRRCCRRCCRRCCRRCCRRCCRRCCR");

    for (candidate, metric) in [
        (table("scan", 512, 2048), "regression scan ns-per-element:"),
        (table("scan", 256, 4096), "regression scan growth-percent:"),
        (table("other", 256, 1024), ""),
        (baseline.replace("256 ns", "inf ns"), ""),
    ] {
        result.clear();
        let error = crate::report::compare(
            &["scan"],
            256,
            |_| Ok(baseline.clone()),
            |_| Ok(candidate.clone()),
            &mut result,
        )
        .expect_err("unusable or regressed candidate must fail");
        assert_ne!(error.to_string(), "");
        if !metric.is_empty() {
            assert!(String::from_utf8_lossy(&result).contains(metric));
        }
    }
    let faster_n = table("scan", 128, 1024);
    result.clear();
    let target = crate::report::compare(
        &["scan"],
        256,
        |_| Ok(baseline.clone()),
        |_| Ok(faster_n.clone()),
        &mut result,
    )
    .expect_err("relative to its own faster N, 4N misses the candidate target");
    assert!(
        target
            .to_string()
            .contains("1 target misses, 0 inconclusive targets")
    );
    assert!(String::from_utf8_lossy(&result).contains("inconclusive scan growth-percent"));
    assert!(String::from_utf8_lossy(&result).contains("cost-per-element-N-to-4N=miss"));
    let mut calls = 0_u8;
    let uncertain = crate::report::compare(
        &["scan"],
        256,
        |_| Ok(baseline.clone()),
        |_| {
            calls += 1;
            Ok(table("scan", 256, if calls < 8 { 1120 } else { 1000 }))
        },
        &mut result,
    )
    .expect_err("a one-block target miss cannot qualify");
    assert!(
        uncertain
            .to_string()
            .contains("0 target misses, 1 inconclusive targets")
    );
    assert!(String::from_utf8_lossy(&result).contains("cost-per-element-N-to-4N=inconclusive"));
}

#[test]
fn invalid_reference_never_qualifies() {
    let baseline = table("scan", 256, 1024);
    let mut result = Vec::new();
    let extra = format!("{baseline}\n{}", table("other", 256, 1024));
    let unexpected = crate::report::compare(
        &["scan"],
        256,
        |_| Ok(extra.clone()),
        |_| Ok(baseline.clone()),
        &mut result,
    )
    .expect_err("extra reference subject must fail");
    assert_ne!(unexpected.to_string(), "growth comparison failed");
    let too_few = baseline.replace("│ mean │ 31", "│ mean │ 3");
    let sample_count = crate::report::compare(
        &["scan"],
        256,
        |_| Ok(too_few.clone()),
        |_| Ok(baseline.clone()),
        &mut result,
    )
    .expect_err("the raw reference must contain the requested sample count");
    assert_eq!(sample_count.to_string(), "expected 31 Divan samples, saw 3");
    let invalid = baseline.replace("256 ns", "inf ns");
    let nonfinite = crate::report::compare(
        &["scan"],
        256,
        |_| Ok(invalid.clone()),
        |_| Ok(baseline.clone()),
        &mut result,
    )
    .expect_err("nonfinite positive reference cannot yield a valid finite growth");
    assert_eq!(nonfinite.to_string(), "invalid Divan median");
    let error = crate::report::compare(
        &["scan"],
        256,
        |_| Err(std::io::Error::other("broken reference")),
        |_| Ok(baseline.clone()),
        &mut result,
    )
    .expect_err("reference failure propagates");
    assert_eq!(error.to_string(), "broken reference");
}
