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

    fn verify<'a>(expected: &u64, actual: u64) -> Result<(), ReplayError>
    where
        Self::Prepared: 'a,
    {
        if *expected == actual {
            Ok(())
        } else {
            Err(ReplayError::new("capture count differs"))
        }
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
