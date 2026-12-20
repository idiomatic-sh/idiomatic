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
fn explicit_test_mode_keeps_the_default_workloads_and_replay_options() {
    for flag in ["--test", "--bench"] {
        assert!(crate::bench_args([flag]).next().is_none());
        let args = [flag, "--samples", "2"];
        assert!(crate::bench_args(args).eq(["--samples", "2"]));
        let options = crate::arguments::parse_os(args).expect("replay options");
        assert_eq!(options.samples.get(), 2);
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
[expected_outputs]
"reader.decode" = ["decoded-count"]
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
    std::fs::write(&manifest, source.replace(r#""expected""#, r#""metadata""#))
        .expect("remove oracle role");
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
    let clock = "\n[entry_clocks]\n\"reader.decode\" = \"reader.item\"\n";
    std::fs::write(&manifest, format!("{source}{clock}")).expect("write clock without a component");
    let undeclared = Capture::load(&manifest).expect_err("clock must belong to a component");
    assert!(
        undeclared
            .to_string()
            .contains("requires a registered component")
    );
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

/// Five registered operation identities exercise independent typed cases in a single invocation.
struct Scenario<const ID: usize>;
const MIXED: usize = 0;
const ZERO: usize = 1;
const LATER: usize = 2;
const UNPREPARED: usize = 3;
const PANICS: usize = 4;
const INTERMITTENT: usize = 5;
static ATTEMPTS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
impl<const ID: usize> ReplayCase<RecordingKit> for Scenario<ID> {
    const OPERATION: OperationId = OperationId::new(
        [
            "sample",
            "sample.outcomes",
            "later",
            "unprepared",
            "panics",
            "intermittent",
        ][ID],
    );
    type Prepared = RecordingKit;
    type Expected = ();
    type Output<'a> = ();
    fn prepare(
        _: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<RecordingKit, ()>, ReplayError> {
        if ID == UNPREPARED {
            return Err(ReplayError::new("wrong input"));
        }
        Ok(Preparation {
            prepared: kit,
            expected: (),
        })
    }
    fn run(state: &mut RecordingKit) {
        if ID == MIXED {
            emit_mixed(state);
        } else {
            assert_ne!(ID, PANICS, "cannot execute this case");
        }
    }
    fn verify<'a>((): &(), (): (), checks: &mut crate::OracleChecks)
    where
        Self::Prepared: 'a,
    {
        if ID == MIXED {
            check_mixed(checks);
        } else if ID == INTERMITTENT
            && ATTEMPTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) == 0
        {
            checks.check("completion", Err(ReplayError::new("first sample changed")));
        } else {
            checks.check("completion", Ok(()));
        }
    }
}
fn emit_mixed(kit: &RecordingKit) {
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
fn check_mixed(checks: &mut crate::OracleChecks) {
    checks.check("ids", Err(ReplayError::new("different ID\tand\nspelling")));
    checks.check("spelling", Ok(()));
    checks.check("ordering", Err(ReplayError::new("reversed")));
}

#[test]
fn every_selected_case_and_sample_reports_independent_results() {
    let fixture =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/typed-point");
    let manifest = Capture::manifest(&fixture);
    let mut output = Vec::new();
    let mut execute = || -> Result<(), ReplayError> {
        let mut suite = ReplaySuite::from_args(["--samples", "2"], &mut output)?;
        suite.run::<Scenario<MIXED>>(&manifest)?;
        suite.run::<Scenario<ZERO>>(&manifest)?;
        suite.run::<Scenario<LATER>>(fixture.join("missing"))?;
        suite.run::<Scenario<UNPREPARED>>(&manifest)?;
        suite.run::<Scenario<PANICS>>(&manifest)?;
        suite.run::<Scenario<INTERMITTENT>>(&manifest)?;
        suite.run::<Scenario<LATER>>(&manifest)?;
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
    assert!(!report.contains("REPLAY\tsample\t"));
    assert!(!report.contains("POINT\tsample.point\t"));
    assert!(report.contains("REPLAY\tlater\tsample=2"));
    assert!(!report.contains("REPLAY\tintermittent\tsample=1"));
    assert!(report.contains("REPLAY\tintermittent\tsample=2"));
    assert!(report.contains("CHECK-SUMMARY\tpassed="));
    assert!(report.contains("different ID\\tand\\nspelling"));
    assert!(report.contains("FAIL\tlater\tcapture\tcase"));
    assert!(report.contains("FAIL\tlater\tverification\tsample=2 blocked by invalid capture"));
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
    suite.run::<Scenario<MIXED>>("missing").unwrap();
    suite.run::<Scenario<LATER>>("missing").unwrap();
    suite.finish().unwrap();
    assert_eq!(output, b"later\n");
    let mut full: &mut [u8] = &mut [];
    let mut broken_writer = ReplaySuite::from_args(["--samples", "1"], &mut full).unwrap();
    assert!(broken_writer.run::<Scenario<LATER>>("missing").is_err());
}

fn write_valid_corpus_capture(dir: &std::path::Path) {
    let manifest_source = "corpus_revision = \"1111111111111111111111111111111111111111\"\nengine_revision = \"2222222222222222222222222222222222222222\"\n[[files]]\npath = \"input.txt\"\nroles = [\"input\", \"expected\"]\nsha256 = \"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad\"\n[operations]\n\"reader.decode\" = 1\n[expected_outputs]\n\"reader.decode\" = [\"decoded-count\"]\n[[points]]\noperation = \"reference.read\"\npoint = \"reader.item\"\ncalls = 1\ncounts = { files_scanned = 2, files_skipped = 1 }\n";
    std::fs::create_dir_all(dir).expect("create corpus capture directory");
    std::fs::write(dir.join("input.txt"), b"abc").expect("write corpus input");
    std::fs::write(Capture::manifest(dir), manifest_source).expect("write corpus manifest");
}

#[test]
fn corpus_matrix_enforces_and_runs_all_standard_corpora() {
    let corpora = crate::standard_corpora().expect("embedded corpora.toml");
    assert!(!corpora.is_empty(), "corpora.toml must not be empty");
    let root = std::env::temp_dir().join(format!("ryo-matrix-{}", std::process::id()));
    let empty_dir = root.join("empty");
    std::fs::create_dir_all(&empty_dir).expect("create empty subject dir");
    let empty_err = Capture::corpus_manifests(&empty_dir).expect_err("empty subject must fail");
    for corpus in corpora {
        let name: &str = (*corpus).into();
        assert!(empty_err.to_string().contains(name), "{name}");
        let partial = root.join(format!("omit-{name}"));
        for other in corpora.iter().filter(|entry| **entry != *corpus) {
            write_valid_corpus_capture(&partial.join(<&str>::from(*other)));
        }
        let mut suite = ReplaySuite::from_args(["--samples", "1"], Vec::new()).expect("suite");
        let err = suite
            .run_corpus_matrix::<VerifyCapture>(&partial)
            .expect_err("missing corpus must fail");
        assert!(err.to_string().contains(name), "{name}: {err}");
    }
    let full = root.join("full");
    for corpus in corpora {
        write_valid_corpus_capture(&full.join(<&str>::from(*corpus)));
    }
    let mut listed = Vec::new();
    let mut list_suite = ReplaySuite::from_args(["--list"], &mut listed).expect("list suite");
    list_suite
        .run_corpus_matrix::<VerifyCapture>(&full)
        .expect("list");
    list_suite.finish().expect("finish list");
    assert_eq!(listed, b"reader.decode\n");
    let mut output = Vec::new();
    let mut suite = ReplaySuite::from_args(["--samples", "1"], &mut output).expect("sample suite");
    suite
        .run_corpus_matrix::<VerifyCapture>(&full)
        .expect("run matrix");
    suite.finish().expect("pass matrix");
    let report = str::from_utf8(&output).expect("UTF-8 report");
    for corpus in corpora {
        let name: &str = (*corpus).into();
        assert!(report.contains(&format!("case corpus={name} digest=")));
        assert!(report.contains(&format!("REPLAY\treader.decode\tsample=1\tcorpus={name}\t")));
    }
    let bindings = std::cell::Cell::new(0_usize);
    let mut audit = ReplaySuite::from_args(["--audit"], std::io::sink()).expect("matrix audit");
    audit
        .run_corpus_matrix_with::<VerifyCapture, _>(&full, |kit| {
            bindings.set(bindings.get() + 1);
            kit
        })
        .expect("audit the matrix");
    audit
        .finish()
        .expect("reject the wrong answer in every corpus");
    assert_eq!(bindings.get(), 2 * corpora.len());
    let last: &str = (*corpora.last().expect("non-empty corpora")).into();
    std::fs::write(full.join(last).join("input.txt"), b"tampered").expect("tamper last corpus");
    let mut bad = ReplaySuite::from_args(["--samples", "1"], Vec::new()).expect("bad suite");
    bad.run_corpus_matrix::<VerifyCapture>(&full)
        .expect("record check");
    let fail = bad.finish().expect_err("tampered corpus must fail");
    assert!(
        fail.to_string().contains(&format!("corpus={last}")),
        "{fail}"
    );
    std::fs::remove_dir_all(root).expect("remove matrix test dir");
}

#[test]
fn a_passing_count_cannot_replace_a_missing_output_comparison() {
    let root = std::env::temp_dir().join(format!("ryo-output-contract-{}", std::process::id()));
    write_valid_corpus_capture(&root);
    let manifest = Capture::manifest(&root);
    let source = std::fs::read_to_string(&manifest).unwrap();
    let incomplete = source.replace(
        r#"["decoded-count"]"#,
        r#"["decoded-count", "cell-values"]"#,
    );
    std::fs::write(&manifest, incomplete).unwrap();
    let mut output = Vec::new();
    let mut suite = ReplaySuite::from_args(["--samples", "1"], &mut output).unwrap();
    suite.run::<VerifyCapture>(&manifest).unwrap();
    let _missing = suite
        .finish()
        .expect_err("missing output must fail the replay");
    let report = str::from_utf8(&output).unwrap();
    assert!(report.contains("cell-values"));
    assert!(!report.contains("REPLAY\t"));
    for bad in ["[]", r#"[" "]"#, r#"["a","a"]"#, r#"["a", "a "]"#] {
        std::fs::write(&manifest, source.replace(r#"["decoded-count"]"#, bad)).unwrap();
        let _invalid = Capture::load(&manifest).expect_err("invalid output names");
    }
    for bad in [
        source.replace(
            "[expected_outputs]\n\"reader.decode\" = [\"decoded-count\"]\n",
            "",
        ),
        source.replace(
            r#""reader.decode" = ["decoded-count"]"#,
            r#""sibling" = ["decoded-count"]"#,
        ),
    ] {
        std::fs::write(&manifest, bad).unwrap();
        let _mismatch =
            Capture::load(&manifest).expect_err("outputs must match each selected operation");
    }
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn replay_rejects_an_unregistered_operation_or_an_extra_comparison() {
    let root = std::env::temp_dir().join(format!("ryo-operation-contract-{}", std::process::id()));
    write_valid_corpus_capture(&root);
    let manifest = Capture::manifest(&root);
    let source = std::fs::read_to_string(&manifest).unwrap();
    for (invalid, reason) in [
        (
            source.replace("reader.decode", "other"),
            "missing output contract",
        ),
        (
            source.replace("decoded-count", "unrelated"),
            "undeclared output decoded-count",
        ),
    ] {
        std::fs::write(&manifest, invalid).unwrap();
        let mut output = Vec::new();
        let mut suite = ReplaySuite::from_args(["--samples", "1"], &mut output).unwrap();
        suite.run::<VerifyCapture>(&manifest).unwrap();
        let _failure = suite.finish().expect_err("unregistered output contract");
        let report = str::from_utf8(&output).unwrap();
        assert!(report.contains(reason), "{report}");
        assert!(!report.contains("REPLAY\t"));
    }
    std::fs::remove_dir_all(&root).unwrap();
}
