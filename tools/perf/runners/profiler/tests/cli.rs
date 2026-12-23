//! Run the actual binary on the immutable input owned by the Ryo benchmark tool.
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

/// Path to the captured Django instrumentation call.
fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../replay/tests/fixtures/instruments/django-index-build")
}

#[test]
fn profiles_the_observed_django_instrumentation_call() {
    let process = Command::new(env!("CARGO_BIN_EXE_ryo-profile"))
        .arg(fixture())
        .output()
        .expect("launch profiler");
    assert!(
        process.status.success(),
        "{}",
        String::from_utf8_lossy(&process.stderr)
    );
    let report = String::from_utf8(process.stdout).expect("text report");
    assert!(
        report
            .lines()
            .any(|line| line.starts_with("PROFILE\twall_ns=")
                && line.contains("\tcaller_thread_cpu_ns="))
    );
    assert!(report.lines().any(|line| line
        == "POINT\ttable.row_lookup.build\tthread=caller\tcalls=1\trows_in=1043\trows_out=1043"));
}

#[test]
fn rejects_a_wrong_observation_and_changed_payload_before_displaying_metrics() {
    let original = fixture();
    let capture = tempfile::tempdir().expect("create isolated capture");
    let directory = capture.path();
    let manifest = fs::read_to_string(original.join("case.toml")).expect("read immutable manifest");
    let rewritten = manifest.replace("rows_out = 1043", "rows_out = 1044");
    assert_ne!(rewritten, manifest);
    fs::write(directory.join("case.toml"), rewritten).expect("write incorrect expectation");
    let copied = fs::copy(original.join("span.toml"), directory.join("span.toml"))
        .expect("copy authentic span");
    assert!(copied > 0);
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_ryo-profile"))
            .arg(directory)
            .output()
            .expect("run candidate")
    };
    let mismatch = run();
    fs::write(directory.join("span.toml"), "changed").expect("modify input");
    let corrupt = run();
    assert!(!mismatch.status.success());
    assert!(
        String::from_utf8_lossy(&mismatch.stderr)
            .contains("point.table.row_lookup.build.count.rows_out: expected=1044 observed=1043")
    );
    assert_eq!(mismatch.stdout, b"");
    assert!(!corrupt.status.success());
    assert!(String::from_utf8_lossy(&corrupt.stderr).contains("digest mismatch"));
    assert_eq!(corrupt.stdout, b"");
}

#[test]
fn requires_one_capture_directory() {
    for arguments in [
        Vec::new(),
        vec!["one", "two"],
        vec!["one", "--self-time"],
        vec!["one", "--unknown", "out.tsv"],
    ] {
        let process = Command::new(env!("CARGO_BIN_EXE_ryo-profile"))
            .args(arguments)
            .output()
            .expect("run profiler command");
        assert!(!process.status.success());
        assert!(
            String::from_utf8_lossy(&process.stderr).contains("usage: ryo-profile CASE_DIRECTORY")
        );
        assert_eq!(process.stdout, b"");
    }
}

#[test]
fn self_time_writes_verified_point_rows_and_keeps_stdout() {
    let dir = tempfile::tempdir().expect("create report directory");
    let path = dir.path().join("report.tsv");
    let output = Command::new(env!("CARGO_BIN_EXE_ryo-profile"))
        .arg(fixture())
        .arg("--self-time")
        .arg(&path)
        .output()
        .expect("run profiler");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.starts_with(b"PROFILE\t"));
    let tsv = fs::read_to_string(&path).expect("read self time");
    let mut lines = tsv.lines();
    assert_eq!(
        lines.next(),
        Some(
            "corpus\tcategory\tname\tself_wall_ms\tself_cpu_ms\tcalls\trows_out\tcount_name\tcount_total"
        )
    );
    let point = lines
        .find(|line| line.contains("\tpoint\ttable.row_lookup.build\t"))
        .expect("profiled captured point");
    let fields: Vec<_> = point.split('\t').collect();
    assert_eq!(fields.len(), 9);
    assert_eq!(fields[0], fixture().to_string_lossy());
    for clock in &fields[3..5] {
        assert!(clock.parse::<f64>().is_ok_and(|ms| ms >= 0.0_f64));
    }
    assert_eq!(&fields[5..7], ["1", "1043"]);
}

#[cfg(unix)]
#[test]
fn invalid_corpus_does_not_create_or_truncate_a_report() {
    let capture = tempfile::Builder::new()
        .prefix("invalid\t")
        .tempdir()
        .expect("create capture");
    let dir = capture.path();
    for file in ["case.toml", "span.toml"] {
        assert!(fs::copy(fixture().join(file), dir.join(file)).expect("copy capture") > 0);
    }
    let path = dir.join("out.tsv");
    let run = || {
        let output = Command::new(env!("CARGO_BIN_EXE_ryo-profile"))
            .arg(dir)
            .arg("--self-time")
            .arg(&path)
            .output()
            .expect("run profiler");
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("invalid TSV field"));
    };
    run();
    assert!(!path.exists());
    fs::write(&path, "original").expect("write sentinel");
    run();
    assert_eq!(fs::read_to_string(path).expect("read report"), "original");
}
