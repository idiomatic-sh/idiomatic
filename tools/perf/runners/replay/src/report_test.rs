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

/// Machine-readable requirement records from the combined human and protocol output.
fn check_rows(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|line| line.starts_with("CHECK\t"))
        .collect()
}

/// Preserve the original numeric records and distinguish collection from qualification.
fn assert_collection(output: &[u8], expected: &str, subjects: &[&str]) {
    let text = std::str::from_utf8(output).expect("UTF-8 report");
    let numeric = text
        .lines()
        .filter(|line| line.contains(" ns-per-element="));
    assert!(
        numeric.eq(expected.lines()),
        "original numeric records must match"
    );
    assert!(text.contains("Collection only."));
    let rows: Vec<_> = check_rows(text);
    assert_eq!(rows.len(), subjects.len() * 2);
    for subject in subjects {
        for requirement in ["measurement-at-N", "measurement-at-4N"] {
            assert!(rows.iter().any(|row| {
                row.starts_with(&format!("CHECK\tPASS\t{subject}\t{requirement}\tmeasured "))
            }));
        }
    }
}

/// Malformed observations can report the protocol failure but can never pass a requirement.
fn assert_protocol_failure(output: &[u8]) {
    let text = std::str::from_utf8(output).expect("UTF-8 failure report");
    let checks: Vec<_> = check_rows(text);
    assert!(
        matches!(checks.as_slice(), [row] if row.starts_with("CHECK\tFAIL\tperformance\tmeasurement-protocol\t"))
    );
}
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
    assert_collection(&output, &expected, &TABLE_OPERATIONS);
    for broken in [
        table.lines().skip(3).collect::<Vec<_>>().join("\n"),
        table.replacen("shape/from", "shape/columns", 1),
        table.replacen("1024", "256", 1),
        table.replacen("1024", "512", 1),
        table.replacen("256 ns", "NaN ns", 1),
        table.replacen("256 ns", "0 ns", 1),
    ] {
        let mut partial = Vec::new();
        let _error = write(&TABLE_OPERATIONS, &broken, 256, &mut partial)
            .expect_err("invalid benchmark table");
        assert_protocol_failure(&partial);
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
    assert_collection(&output, &expected, &OPERATIONS);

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
        let _error =
            write(&OPERATIONS, &broken, 4096, &mut partial).expect_err("invalid benchmark table");
        assert_protocol_failure(&partial);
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
    let faster_n = table("scan", 251, 1024); // A 1.99% rise still misses this caller's zero-growth target.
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
    assert_eq!(
        sample_count.to_string(),
        "scan at 256: expected 31 Divan samples, saw 3"
    );
    let invalid = baseline.replace("256 ns", "inf ns");
    let nonfinite = crate::report::compare_with_two_percent_scaling(
        &["scan"],
        256,
        |_| Ok(invalid.clone()),
        |_| Ok(baseline.clone()),
        &mut result,
    )
    .expect_err("nonfinite positive reference cannot yield a valid finite growth");
    assert_eq!(nonfinite.to_string(), "scan at 256: invalid Divan median");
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

#[test]
fn qualifications_report_each_independent_requirement() {
    let subjects = ["steady", "n-only", "four-n-only", "ratio-only", "uncertain"];
    let reference = subjects.map(|subject| table(subject, 256, 1024)).join("\n");
    let mut runs = 0_usize;
    let mut output = Vec::new();
    let error = crate::report::compare(
        &subjects,
        256,
        |_| Ok(reference.clone()),
        |_| {
            runs += 1;
            Ok([
                table(subjects[0], 256, 1024),
                table(subjects[1], 512, 1024),
                table(subjects[2], 256, 2048),
                table(subjects[3], 128, 1024),
                table(subjects[4], 256, if runs <= 7 { 1100 } else { 1000 }),
            ]
            .join("\n"))
        },
        &mut output,
    )
    .expect_err("independent failures reject the package");
    assert!(
        error
            .to_string()
            .contains("3 reference regressions, 2 target misses, 1 inconclusive targets")
    );
    let text = String::from_utf8(output).expect("UTF-8 verdicts");
    let checks = check_rows(&text);
    assert_eq!(checks.len(), 4 * subjects.len());
    let expected = [
        ["PASS", "PASS", "PASS", "PASS"],
        ["FAIL", "PASS", "PASS", "PASS"],
        ["PASS", "FAIL", "FAIL", "FAIL"],
        ["PASS", "PASS", "PASS", "FAIL"],
        ["PASS", "PASS", "PASS", "FAIL"],
    ];
    let requirements = [
        "reference-at-N",
        "reference-at-4N",
        "reference-growth-with-slower-4N",
        "absolute-scaling",
    ];
    for ((subject, verdicts), rows) in subjects
        .into_iter()
        .zip(expected)
        .zip(checks.as_chunks::<4>().0)
    {
        for ((row, verdict), requirement) in rows.iter().zip(verdicts).zip(requirements) {
            assert!(
                row.starts_with(&format!("CHECK\t{verdict}\t{subject}\t{requirement}\t")),
                "{row}"
            );
        }
    }
    assert!(text.contains("ratio-only\treference-growth-with-slower-4N\tno confirmed regression"));
    assert!(text.contains("ratio-only\tabsolute-scaling\ttarget missed"));
    assert!(text.contains("uncertain\tabsolute-scaling\tinconclusive"));
}

#[test]
fn interrupted_confirmation_emits_no_success_verdicts() {
    let reference = table("scan", 256, 1024);
    let mut calls = 0_u8;
    let mut output = Vec::new();
    let error = crate::report::compare(
        &["scan"],
        256,
        |_| Ok(reference.clone()),
        |_| {
            calls += 1;
            if calls == 8 {
                Err(std::io::Error::other("pricing failed\nsecond line"))
            } else {
                Ok(reference.clone())
            }
        },
        &mut output,
    )
    .expect_err("missing confirmation");
    assert!(error.to_string().starts_with("pricing failed"));
    assert_protocol_failure(&output);
    let text = String::from_utf8(output).expect("UTF-8 protocol failure");
    assert!(
        text.contains("block=1 pair=7 subject=scan"),
        "retain complete raw observations"
    );
    assert!(text.contains("candidate block 2 pair 1: pricing failed\\nsecond line"));
    assert!(!text.contains("qualification reference-regressions="));
}

#[test]
fn two_percent_requires_all_fourteen_and_keeps_reference_checks() {
    for (first, last, split, original, target, reference_regression) in [
        ("4.691999 ns", "4.691999 ns", 14, 8, "observed", false),
        ("4.692 ns", "4692 ps", 7, 8, "observed", false),
        ("4.692001 ns", "4.692001 ns", 14, 8, "miss", false),
        ("6 ns", "6 ns", 14, 8, "miss", false),
        ("4.692 ns", "0.004692001 µs", 13, 8, "inconclusive", false),
        ("6 ns", "4.692 ns", 7, 8, "inconclusive", false),
        ("4.692 ns", "4.6920e-3 µs", 7, 4, "observed", true),
    ] {
        let mut calls = 0_u8;
        let mut output = Vec::new();
        let result = crate::report::compare_with_two_percent_scaling(
            &["scan"],
            256,
            |_| Ok(table("scan", 1, original).replace("1 ns", "1.15 ns")),
            |_| {
                calls += 1;
                Ok(table("scan", 1, 4)
                    .replace("1 ns", "1.15 ns")
                    .replace("4 ns", if calls <= split { first } else { last }))
            },
            &mut output,
        );
        assert_eq!(calls, 14);
        assert_eq!(
            result.is_ok(),
            target == "observed" && !reference_regression
        );
        let report = String::from_utf8(output).expect("UTF-8 scaling result");
        assert!(
            report.contains(&format!("cost-per-element-N-to-4N={target} ")),
            "{report}"
        );
        assert!(report.contains("limit=2% inclusive"));
        assert_eq!(
            report.contains("regression scan ns-per-element-4n:"),
            reference_regression
        );
    }
}

/// Mirror of Asymptote's exact wire schema (`deny_unknown_fields` + spread invariants).
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct AsymptoteMetricSchema {
    value: f64,
    #[serde(default)]
    lower_value: Option<f64>,
    #[serde(default)]
    upper_value: Option<f64>,
}

/// Verify a serialized BMF JSON document satisfies every Asymptote acceptance rule.
fn parse_asymptote_bmf(
    json: &str,
) -> std::collections::BTreeMap<String, std::collections::BTreeMap<String, AsymptoteMetricSchema>> {
    let parsed: std::collections::BTreeMap<
        String,
        std::collections::BTreeMap<String, AsymptoteMetricSchema>,
    > = serde_json::from_str(json).expect("valid Asymptote BMF JSON");
    assert!(
        !parsed.is_empty(),
        "BMF document must hold at least one benchmark"
    );
    let mut count = 0_usize;
    for (benchmark, measures) in &parsed {
        assert!(!benchmark.is_empty(), "benchmark name must be non-empty");
        for (measure, metric) in measures {
            assert!(!measure.is_empty(), "measure name must be non-empty");
            for number in [Some(metric.value), metric.lower_value, metric.upper_value]
                .into_iter()
                .flatten()
            {
                assert!(
                    number.is_finite() && number >= 0.0_f64,
                    "{benchmark}/{measure} has invalid number {number}"
                );
            }
            if let Some(lower) = metric.lower_value {
                assert!(
                    lower <= metric.value,
                    "{benchmark}/{measure}: lower_value {lower} > value {}",
                    metric.value
                );
            }
            if let Some(upper) = metric.upper_value {
                assert!(
                    upper >= metric.value,
                    "{benchmark}/{measure}: upper_value {upper} < value {}",
                    metric.value
                );
            }
            count += 1;
        }
    }
    assert!(count > 0, "BMF document must hold at least one measurement");
    parsed
}

/// Assert exact IEEE-754 equality on a parsed BMF metric without `float_cmp`.
fn assert_metric(
    metric: &AsymptoteMetricSchema,
    value: f64,
    lower: Option<f64>,
    upper: Option<f64>,
) {
    assert_eq!(metric.value.to_bits(), value.to_bits());
    assert_eq!(
        metric.lower_value.map(f64::to_bits),
        lower.map(f64::to_bits)
    );
    assert_eq!(
        metric.upper_value.map(f64::to_bits),
        upper.map(f64::to_bits)
    );
}

#[test]
fn bmf_collector_emits_exact_asymptote_schema_with_spreads() {
    let mut collector = crate::report::BmfCollector::default();
    let op = crate::OperationId::new("operators.project");
    // Single sample: exact values without spread bounds.
    collector.record(op, None, 1_500, 1_200, 3, Some(15));
    // Odd sample count (3): integer median + min/max spread.
    let corpus_odd = crate::CorpusName::new("django");
    collector.record(op, Some(corpus_odd), 3_000, 2_400, 2, Some(7));
    collector.record(op, Some(corpus_odd), 1_000, 1_000, 2, Some(7));
    collector.record(op, Some(corpus_odd), 2_000, 2_000, 2, Some(7));
    // Even sample count (2) with odd difference: half-step float median + min/max spread.
    let corpus_even = crate::CorpusName::new("fastapi");
    collector.record(op, Some(corpus_even), 100, 50, 0, None);
    collector.record(op, Some(corpus_even), 103, 52, 0, None);

    let mut buffer = Vec::new();
    collector
        .write_json(&mut buffer)
        .expect("serialize BMF JSON");
    let text = String::from_utf8(buffer).expect("UTF-8 BMF JSON");
    let doc = parse_asymptote_bmf(&text);

    let single = doc
        .get("operators.project")
        .expect("single capture benchmark");
    assert_metric(&single["wall_ns"], 1_500.0_f64, None, None);
    assert_metric(&single["cpu_ns"], 1_200.0_f64, None, None);
    assert_metric(&single["points"], 3.0_f64, None, None);
    assert_metric(&single["answer_count"], 15.0_f64, None, None);

    let odd = doc
        .get("operators.project/django")
        .expect("odd-sample corpus benchmark");
    assert_metric(
        &odd["wall_ns"],
        2_000.0_f64,
        Some(1_000.0_f64),
        Some(3_000.0_f64),
    );
    assert_metric(
        &odd["cpu_ns"],
        2_000.0_f64,
        Some(1_000.0_f64),
        Some(2_400.0_f64),
    );
    assert_metric(&odd["points"], 2.0_f64, None, None);
    assert_metric(&odd["answer_count"], 7.0_f64, None, None);

    let even = doc
        .get("operators.project/fastapi")
        .expect("even-sample corpus benchmark");
    assert_metric(
        &even["wall_ns"],
        101.5_f64,
        Some(100.0_f64),
        Some(103.0_f64),
    );
    assert_metric(&even["cpu_ns"], 51.0_f64, Some(50.0_f64), Some(52.0_f64));
    assert_metric(&even["points"], 0.0_f64, None, None);
    assert!(!even.contains_key("answer_count"));

    // Empty collector must be refused rather than emitting `{}`.
    let mut empty = Vec::new();
    let err = crate::report::BmfCollector::default()
        .write_json(&mut empty)
        .expect_err("empty BMF document must fail");
    assert!(err.to_string().contains("no BMF measurements"));
}

struct BmfCase;

impl crate::ReplayCase<crate::RecordingKit> for BmfCase {
    const OPERATION: crate::OperationId = crate::OperationId::new("bmf.sample");
    type Prepared = crate::RecordingKit;
    type Expected = u64;
    type Output<'a> = u64;

    fn prepare(
        capture: &crate::Capture,
        kit: crate::RecordingKit,
    ) -> Result<crate::Preparation<crate::RecordingKit, u64>, crate::ReplayError> {
        Ok(crate::Preparation {
            prepared: kit,
            expected: capture.operation_count(Self::OPERATION)?,
        })
    }

    fn run(state: &mut crate::RecordingKit) -> u64 {
        use instrumentation::{Instruments as _, MeasurementCount, PointName};
        let point = PointName::from("bmf.point");
        let start = state.enter(point);
        state.leave(
            start,
            &[MeasurementCount {
                name: "items".into(),
                value: 4.into(),
            }],
        );
        2
    }

    fn verify<'a>(expected: &u64, actual: u64, checks: &mut crate::OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "exact-count",
            if *expected == actual {
                Ok(())
            } else {
                Err(crate::ReplayError::new("count mismatch"))
            },
        );
    }
}

#[test]
fn bmf_replay_suite_emits_valid_json_and_fails_cleanly_on_error() {
    use crate::{Capture, Suite};

    let dir = std::env::temp_dir().join(format!("ryo-replay-bmf-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create temp capture dir");
    let manifest = Capture::manifest(&dir);
    let source = r#"
corpus_revision = "1111111111111111111111111111111111111111"
engine_revision = "2222222222222222222222222222222222222222"
[[files]]
path = "input.txt"
roles = ["input", "expected"]
sha256 = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
[operations]
"bmf.sample" = 2
[expected_outputs]
"bmf.sample" = ["exact-count"]
[[points]]
operation = "bmf.sample"
point = "bmf.point"
calls = 1
counts = { items = 4 }
"#;
    std::fs::write(dir.join("input.txt"), b"abc").expect("write input");
    std::fs::write(&manifest, source).expect("write manifest");

    let mut bmf_out = Vec::new();
    let mut suite = Suite::from_args(["--bmf", "--samples", "3"], &mut bmf_out).expect("bmf suite");
    suite.run::<BmfCase>(&manifest).expect("run bmf case");
    suite.finish().expect("finish bmf suite");
    let bmf_text = String::from_utf8(bmf_out).expect("UTF-8 BMF");
    assert!(
        !bmf_text.contains("CHECK\t"),
        "no text checks in BMF stdout"
    );
    assert!(!bmf_text.contains("REPLAY\t"), "no text rows in BMF stdout");
    let doc = parse_asymptote_bmf(&bmf_text);
    let bench = doc.get("bmf.sample").expect("bmf.sample benchmark");
    assert!(bench["wall_ns"].lower_value.is_some());
    assert!(bench["wall_ns"].upper_value.is_some());
    assert!(bench["cpu_ns"].lower_value.is_some());
    assert!(bench["cpu_ns"].upper_value.is_some());
    assert_metric(&bench["points"], 1.0_f64, None, None);
    assert_metric(&bench["answer_count"], 2.0_f64, None, None);

    // A failing oracle in --bmf mode must fail finish() and emit nothing on stdout.
    std::fs::write(
        &manifest,
        source.replace("\"bmf.sample\" = 2", "\"bmf.sample\" = 9"),
    )
    .expect("write failing manifest");
    let mut failed_out = Vec::new();
    let mut failing_suite =
        Suite::from_args(["--bmf", "--samples", "1"], &mut failed_out).expect("failing suite");
    failing_suite
        .run::<BmfCase>(&manifest)
        .expect("record failing sample");
    let err = failing_suite
        .finish()
        .expect_err("oracle mismatch must fail in BMF mode");
    assert!(err.to_string().contains("replay checks failed"));
    assert!(
        failed_out.is_empty(),
        "failed BMF run must not emit partial JSON or CHECK lines"
    );

    std::fs::remove_dir_all(&dir).expect("clean temp capture dir");
}

#[test]
fn bmf_env_format_respects_list_and_rejects_unknown() {
    let mut opts = crate::arguments::parse(Vec::new()).expect("default options");
    crate::arguments::apply_env_format(&mut opts, Some(std::ffi::OsStr::new("bmf")))
        .expect("bmf env");
    assert!(matches!(opts.mode, crate::arguments::OutputMode::Bmf));

    let mut list_opts = crate::arguments::parse(vec![String::from("--list")]).expect("list");
    crate::arguments::apply_env_format(&mut list_opts, Some(std::ffi::OsStr::new("bmf")))
        .expect("list wins over env");
    assert!(matches!(list_opts.mode, crate::arguments::OutputMode::List));

    let mut text_opts = crate::arguments::parse(Vec::new()).expect("text");
    crate::arguments::apply_env_format(&mut text_opts, Some(std::ffi::OsStr::new("text")))
        .expect("text env");
    assert!(matches!(
        text_opts.mode,
        crate::arguments::OutputMode::Sample
    ));

    let bad =
        crate::arguments::apply_env_format(&mut text_opts, Some(std::ffi::OsStr::new("yaml")))
            .expect_err("invalid format must fail");
    assert!(bad.to_string().contains("unknown RYO_REPLAY_FORMAT"));
}

/// Exercise the actual stderr protocol without changing the parent process environment.
#[test]
fn contract_receipt_identifies_the_test_checker_and_concrete_adapter() {
    struct DemoAdapter;
    if std::env::var_os("RYO_RECEIPT_CHILD").is_some() {
        crate::report::contract_subject("demo::fixtures::contract", &DemoAdapter);
        return;
    }
    let current = std::thread::current();
    let test = current.name().expect("named library test");
    let adapter = std::any::type_name::<DemoAdapter>();
    let expected = format!("CONTRACT\t{test}\tdemo::fixtures::contract\t{adapter}\n");
    for enabled in [false, true] {
        let mut child = std::process::Command::new(std::env::current_exe().expect("test binary"));
        let _: &mut std::process::Command = child
            .args(["--exact", test])
            .env("RYO_RECEIPT_CHILD", "1")
            .env_remove("RYO_CONTRACT_RECEIPTS");
        if enabled {
            let _: &mut std::process::Command = child.env("RYO_CONTRACT_RECEIPTS", "1");
        }
        let output = child.output().expect("receipt child");
        assert!(output.status.success());
        assert_eq!(
            output.stderr,
            if enabled { expected.as_bytes() } else { &[] }
        );
    }
}
