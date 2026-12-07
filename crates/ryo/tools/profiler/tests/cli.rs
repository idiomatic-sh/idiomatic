//! Run the actual binary on the immutable input owned by the Ryo benchmark tool.
use std::{path::Path, process::Command};

#[test]
fn profiles_the_observed_django_instrumentation_call() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../benchmark/tests/fixtures/instruments/django-index-build");
    let process = Command::new(env!("CARGO_BIN_EXE_ryo-profile"))
        .arg(fixture)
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
    use std::fs;
    let original = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../benchmark/tests/fixtures/instruments/django-index-build");
    let directory =
        std::env::temp_dir().join(format!("ryo-profiler-negative-{}", std::process::id()));
    fs::create_dir_all(&directory).expect("create isolated capture");
    let manifest = fs::read_to_string(original.join("case.toml")).expect("read immutable manifest");
    let rewritten = manifest.replace("rows_out = 1043", "rows_out = 1044");
    assert_ne!(rewritten, manifest);
    fs::write(directory.join("case.toml"), rewritten).expect("write incorrect expectation");
    let copied = fs::copy(original.join("span.toml"), directory.join("span.toml"))
        .expect("copy authentic span");
    assert!(copied > 0);
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_ryo-profile"))
            .arg(&directory)
            .output()
            .expect("run candidate")
    };
    let mismatch = run();
    fs::write(directory.join("span.toml"), "changed").expect("modify input");
    let corrupt = run();
    fs::remove_dir_all(directory).expect("remove test capture");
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
    for arguments in [Vec::new(), vec!["one", "two"]] {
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
