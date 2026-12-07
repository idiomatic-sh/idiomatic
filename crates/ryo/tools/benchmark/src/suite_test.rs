//! Public replay-runner contract checks.
use crate::{Capture, RecordingKit, ReplayCase, ReplayError, suite::ReplaySuite};
use crate::{OperationId, Preparation};
use instrumentation::{Instruments as _, MeasurementCount, PointName};

struct VerifyCapture;

impl ReplayCase<RecordingKit> for VerifyCapture {
    const OPERATION: OperationId = OperationId::new("reader.decode");
    type Prepared = ();
    type Expected = u64;
    type Output<'a> = u64;

    fn prepare(capture: &Capture, kit: RecordingKit) -> Result<Preparation<(), u64>, ReplayError> {
        let point = PointName::from("reader.item");
        let start = kit.enter(point);
        kit.leave(
            start,
            &[
                MeasurementCount {
                    name: "files_scanned".into(),
                    value: 2.into(),
                },
                MeasurementCount {
                    name: "files_skipped".into(),
                    value: 1.into(),
                },
            ],
        );
        kit.verify_points(capture, OperationId::new("reference.read"))?;
        let missing_count = capture
            .operation_count(OperationId::new("absent"))
            .expect_err("the reference has no count for this operation");
        assert!(missing_count.to_string().contains("absent"));
        assert_eq!(capture.only_input()?, b"abc");
        assert_eq!(capture.file("input.txt")?, b"abc");
        Ok(Preparation {
            prepared: (),
            expected: capture.operation_count(Self::OPERATION)?,
        })
    }

    fn run((): &mut ()) -> u64 {
        1
    }

    fn verify<'a>(expected: &u64, actual: u64, checks: &mut crate::OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "decoded-count",
            if *expected == actual {
                Ok(())
            } else {
                Err(ReplayError::new("capture count differs"))
            },
        );
    }
}

#[test]
fn collection_resets_preparation_and_checks_the_declared_count() {
    let directory = std::env::temp_dir().join(format!("ryo-replay-suite-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("create test capture");
    let manifest = Capture::manifest(&directory);
    let source = r#"
corpus_revision = "1111111111111111111111111111111111111111"
engine_revision = "2222222222222222222222222222222222222222"
[[files]]
path = "input.txt"
roles = ["input", "expected"]
sha256 = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
[operations]
"reader.decode" = 1
[[points]]
operation = "reference.read"
point = "reader.item"
calls = 1
counts = { files_scanned = 2, files_skipped = 1 }
"#;
    std::fs::write(directory.join("input.txt"), b"abc").expect("write test input");
    std::fs::write(&manifest, source).expect("write test manifest");
    let mut output = Vec::new();
    let mut suite = ReplaySuite::from_args(["--samples", "1"], &mut output).expect("one sample");
    suite
        .run::<VerifyCapture>(&manifest)
        .expect("collect one capture");
    suite.finish().expect("one matching case");
    let report = str::from_utf8(&output).expect("text report");
    assert!(report.contains("OPERATIONS\treader.decode\tcount=1"));
    assert!(report.contains("REPLAY\treader.decode\tsample=1"));
    std::fs::write(directory.join("input.txt"), b"abd").expect("alter the artifact");
    let mismatch = Capture::load(&manifest).expect_err("changed bytes must fail before replay");
    assert!(
        mismatch
            .to_string()
            .contains("digest mismatch for input.txt")
    );
    std::fs::write(directory.join("input.txt"), b"abc").expect("restore the artifact");
    std::fs::write(&manifest, source.replace("expected", "metadata")).expect("remove oracle role");
    let missing = Capture::load(&manifest).expect_err("metadata cannot act as an oracle");
    assert!(missing.to_string().contains("requires input and expected"));
    let counts = "counts = { files_scanned = 2, files_skipped = 1 }";
    for invalid in [
        "rows_in = 2",
        "rows_out = 1",
        "",
        "counts = {}\nrows_in = 2",
        "counts = {}\nrows_in = 2\nrows_out = 1",
        "counts = {}\nunknown = 1",
    ] {
        std::fs::write(&manifest, source.replace(counts, invalid)).expect("write invalid counters");
        let error =
            Capture::load(&manifest).expect_err("count forms must be complete and exclusive");
        assert!(
            error
                .to_string()
                .contains("named counts or a complete legacy")
        );
    }
    std::fs::write(&manifest, format!("format = 2\n{source}")).expect("plant a future schema");
    let unsupported =
        Capture::load(&manifest).expect_err("the runner only decodes the known version");
    assert!(
        unsupported
            .to_string()
            .contains("unsupported capture format")
    );
    std::fs::remove_dir_all(directory).expect("remove test capture");
    // The public parser must also return an actionable error for libtest's own switches.
    let option_error =
        ReplaySuite::from_args(["--exact"], std::io::sink()).expect_err("libtest-only switch");
    assert!(option_error.to_string().contains("unknown replay option"));
}

#[cfg(unix)]
#[test]
fn non_utf8_native_arguments_return_a_diagnostic() {
    use std::{ffi::OsString, os::unix::ffi::OsStringExt as _};
    let error = ReplaySuite::from_args([OsString::from_vec(vec![0xff])], std::io::sink())
        .expect_err("invalid native argument text");
    assert!(error.to_string().contains("valid UTF-8"));
}

/// Small case variants run through exactly the same registration and failure paths as package benches.
trait Scenario {
    const NAME: &'static str;
    fn prepare() -> Result<(), ReplayError> {
        Ok(())
    }
    fn produce(_kit: &RecordingKit) {}
    fn verify(checks: &mut crate::OracleChecks) {
        checks.check("completion", Ok(()));
    }
}

impl<C: Scenario> ReplayCase<RecordingKit> for C {
    const OPERATION: OperationId = OperationId::new(C::NAME);
    type Prepared = RecordingKit;
    type Expected = ();
    type Output<'a> = ();
    fn prepare(
        _: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<RecordingKit, ()>, ReplayError> {
        C::prepare()?;
        Ok(Preparation {
            prepared: kit,
            expected: (),
        })
    }
    fn run(kit: &mut RecordingKit) {
        Self::produce(kit);
    }
    fn verify<'a>((): &(), (): (), checks: &mut crate::OracleChecks)
    where
        Self::Prepared: 'a,
    {
        <Self as Scenario>::verify(checks);
    }
}

struct Mixed;
impl Scenario for Mixed {
    const NAME: &'static str = "sample";
    fn produce(kit: &RecordingKit) {
        let point = PointName::from("sample.point");
        let start = kit.enter(point);
        kit.leave(
            start,
            &[
                MeasurementCount {
                    name: "files_scanned".into(),
                    value: 17.into(),
                },
                MeasurementCount {
                    name: "extra".into(),
                    value: 0.into(),
                },
            ],
        );
        kit.outcome(point, "unexpected".into());
    }
    fn verify(checks: &mut crate::OracleChecks) {
        checks.check("ids", Err(ReplayError::new("different ID\tand\nspelling")));
        checks.check("spelling", Ok(()));
        checks.check("ordering", Err(ReplayError::new("reversed")));
    }
}

struct Zero;
impl Scenario for Zero {
    const NAME: &'static str = "sample.outcomes";
}

struct Later;
impl Scenario for Later {
    const NAME: &'static str = "later";
}

struct Unprepared;
impl Scenario for Unprepared {
    const NAME: &'static str = "unprepared";
    fn prepare() -> Result<(), ReplayError> {
        Err(ReplayError::new("wrong input"))
    }
}

struct Panics;
impl Scenario for Panics {
    const NAME: &'static str = "panics";
    fn produce(_: &RecordingKit) {
        panic!("operation cannot run");
    }
}

#[test]
fn every_selected_case_and_sample_reports_independent_results() {
    let fixture =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/typed-point");
    let manifest = Capture::manifest(&fixture);
    let mut output = Vec::new();
    let mut execute = || -> Result<(), ReplayError> {
        let mut suite = ReplaySuite::from_args(["--samples", "2"], &mut output)?;
        suite.run::<Mixed>(&manifest)?;
        suite.run::<Zero>(&manifest)?;
        suite.run::<Later>(fixture.join("missing"))?;
        suite.run::<Unprepared>(&manifest)?;
        suite.run::<Panics>(&manifest)?;
        suite.run::<Later>(&manifest)?;
        suite.finish()
    };
    let error = execute().expect_err("unmet requirements must fail the default caller");
    assert!(error.to_string().contains("replay checks failed"));
    let report = str::from_utf8(&output).expect("UTF-8");
    let rows: Vec<_> = report
        .lines()
        .filter(|line| line.starts_with("CHECK\t"))
        .collect();
    assert!(rows.iter().all(|row| row.split('\t').count() == 5));
    for sample in ["sample=1", "sample=2"] {
        for check in [
            "FAIL\tsample\toracle.ids",
            "PASS\tsample\toracle.spelling",
            "FAIL\tsample\toracle.ordering",
            "PASS\tsample\tpoint.sample.point.calls",
            "PASS\tsample\tpoint.sample.point.count.files_scanned",
            "FAIL\tsample\tpoint.sample.point.count.files_skipped",
            "FAIL\tsample\tpoint.sample.point.count.extra",
            "FAIL\tsample\tpoint.sample.point.outcome.unexpected",
            "FAIL\tsample.outcomes\tpoint.sample.point.present",
            "FAIL\tsample.outcomes\tpoint.sample.point.calls",
            "FAIL\tsample.outcomes\tpoint.sample.point.outcome.complete",
            "FAIL\tunprepared\tprepare",
            "FAIL\tunprepared\toracle",
            "FAIL\tpanics\trun",
            "FAIL\tpanics\toracle",
            "PASS\tlater\toracle.completion",
        ] {
            assert!(
                rows.iter()
                    .any(|row| row.contains(&format!("CHECK\t{check}\t{sample} "))),
                "{check} {sample}"
            );
        }
    }
    assert!(report.contains("different ID\\tand\\nspelling"));
    assert!(report.contains("FAIL\tlater\tcapture\tcase"));
    assert!(report.contains("expected=0 observed=absent"));
    assert!(report.contains("expected=absent observed=0"));
}

#[test]
fn empty_duplicate_and_unnamed_requirements_cannot_pass() {
    let mut checks = crate::OracleChecks::default();
    assert!(
        checks
            .finish()
            .expect_err("empty verifier")
            .to_string()
            .contains("no oracle")
    );
    checks.check("ids", Ok(()));
    checks.check("ids", Ok(()));
    checks.check(" ", Ok(()));
    let errors = checks.finish().expect_err("ambiguous oracle").to_string();
    assert!(errors.contains("duplicate requirement ids"));
    assert!(errors.contains("empty requirement name"));
}

#[test]
fn selecting_and_listing_remain_exact_and_write_errors_are_hard() {
    let mut output = Vec::new();
    let mut suite = ReplaySuite::from_args(["--list", "--case", "later"], &mut output).unwrap();
    suite.run::<Mixed>("missing").unwrap();
    suite.run::<Later>("missing").unwrap();
    suite.finish().unwrap();
    assert_eq!(output, b"later\n");
    let mut full: &mut [u8] = &mut [];
    let mut suite = ReplaySuite::from_args(["--samples", "1"], &mut full).unwrap();
    assert!(suite.run::<Later>("missing").is_err());
}
