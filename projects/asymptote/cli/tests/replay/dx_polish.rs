//! Replay tests for non-default `--root` remediation hints, `check --plan` summary footers, and perf-only summary
//! output on `check` and `up`.
#![cfg(unix)]

use super::ratchet::{CLEAN, asymptote, git, init_repo, said};

#[test]
fn non_default_root_hints_plan_footer_and_perf_only_summaries_work_end_to_end()
-> Result<(), Box<dyn std::error::Error>> {
    let scene = init_repo();
    let repo = scene.path();
    let sub = repo.join("sub/proj");
    std::fs::create_dir_all(&sub)?;
    std::fs::write(sub.join("lint.sarif"), CLEAN)?;
    std::fs::write(
        sub.join("bench.json"),
        r#"{"suite":{"bytes":{"value":100},"blocks":{"value":10}}}"#,
    )?;
    std::fs::write(
        sub.join("asymptote.toml"),
        "[[tools]]\nid = \"lint\"\ngroups = [\"lint\"]\noutput = \"sarif\"\nrun = [\"cat\", \"lint.sarif\"]\n\n[[tools]]\nid = \"bench\"\ngroups = [\"perf\"]\noutput = \"bmf\"\nrun = [\"cat\", \"bench.json\"]\n",
    )?;
    git(repo, &["add", "."]);
    git(repo, &["commit", "-qm", "base"]);

    verify_plan_hints(repo);
    // Perf-only `check` omits `0 new, 0 resolved; ` and includes `--root sub/proj` in the seed hint.
    let unseeded = asymptote(repo, &["check", "--root", "sub/proj", "--tool", "bench"]);
    assert!(!unseeded.status.success(), "unseeded perf fails");
    let unseeded_out = String::from_utf8_lossy(&unseeded.stdout);
    assert_eq!(
        unseeded_out,
        "unseeded: suite/blocks 10; seed with `asymptote up --root sub/proj --reason <why> --tool bench`\nunseeded: suite/bytes 100; seed with `asymptote up --root sub/proj --reason <why> --tool bench`\nperf: 0 regressed, 2 unseeded, 0 improved, 0 resolved, 0 held\n",
        "perf-only check omits empty SARIF counters and includes --root"
    );

    // Default `--root .` inside `sub/proj` omits `--root` from hints.
    let default_root = asymptote(&sub, &["check", "--root", ".", "--tool", "bench"]);
    assert!(!default_root.status.success(), "unseeded perf fails");
    assert!(
        String::from_utf8_lossy(&default_root.stdout)
            .contains("seed with `asymptote up --reason <why> --tool bench`"),
        "default --root . keeps bare hint: {}",
        said(&default_root)
    );

    // Perf-only `up` prints `2 perf recorded` without `0 recorded, 0 new left; `.
    let seeded = asymptote(
        repo,
        &[
            "up", "--root", "sub/proj", "--tool", "bench", "--reason", "seed",
        ],
    );
    assert!(seeded.status.success(), "{}", said(&seeded));
    assert_eq!(
        String::from_utf8_lossy(&seeded.stdout),
        "recorded perf bench/suite: blocks best 10\nrecorded perf bench/suite: bytes best 100\n2 perf recorded\n",
        "perf-only up omits empty SARIF counters"
    );

    // Perf-only clean `check` prints `perf: ...` without `0 new, 0 resolved; `.
    let held_perf_only = asymptote(repo, &["check", "--root", "sub/proj", "--tool", "bench"]);
    assert!(held_perf_only.status.success(), "{}", said(&held_perf_only));
    assert_eq!(
        String::from_utf8_lossy(&held_perf_only.stdout),
        "perf: 0 regressed, 0 unseeded, 0 improved, 0 resolved, 2 held\n",
        "clean perf-only check omits empty SARIF counters"
    );

    // Mixed SARIF + BMF `check` keeps `0 new, 0 resolved; perf: ...`.
    let held_mixed = asymptote(repo, &["check", "--root", "sub/proj"]);
    assert!(held_mixed.status.success(), "{}", said(&held_mixed));
    assert_eq!(
        String::from_utf8_lossy(&held_mixed.stdout),
        "0 new, 0 resolved; perf: 0 regressed, 0 unseeded, 0 improved, 0 resolved, 2 held\n",
        "mixed SARIF+perf check retains SARIF counters"
    );

    // Withheld improvement includes `--root sub/proj` in `asymptote check` hint.
    std::fs::write(
        sub.join("bench.json"),
        r#"{"suite":{"bytes":{"value":50},"blocks":{"value":10}}}"#,
    )?;
    let improved = asymptote(
        repo,
        &[
            "check",
            "--root",
            "sub/proj",
            "--dry-run",
            "--tool",
            "bench",
        ],
    );
    assert!(improved.status.success(), "{}", said(&improved));
    assert!(
        String::from_utf8_lossy(&improved.stdout)
            .contains("a plain `asymptote check --root sub/proj` rewrites the best"),
        "withheld improvement hint includes --root: {}",
        said(&improved)
    );

    // Resolved perf measure includes `--root sub/proj` in `asymptote down` hint.
    std::fs::write(
        sub.join("bench.json"),
        r#"{"suite":{"bytes":{"value":100}}}"#,
    )?;
    let resolved = asymptote(repo, &["check", "--root", "sub/proj", "--tool", "bench"]);
    assert!(!resolved.status.success(), "resolved perf fails");
    assert!(
        String::from_utf8_lossy(&resolved.stdout)
            .contains("`asymptote down --root sub/proj` drops its record"),
        "resolved perf hint includes --root: {}",
        said(&resolved)
    );
    Ok(())
}

#[test]
fn non_default_root_with_spaces_is_shell_quoted_in_hints() -> Result<(), Box<dyn std::error::Error>>
{
    let scene = init_repo();
    let repo = scene.path();
    let sub = repo.join("my project");
    std::fs::create_dir_all(&sub)?;
    std::fs::write(
        sub.join("bench.json"),
        r#"{"suite":{"bytes":{"value":10}}}"#,
    )?;
    std::fs::write(
        sub.join("asymptote.toml"),
        "[[tools]]\nid = \"bench\"\ngroups = [\"perf\"]\noutput = \"bmf\"\nrun = [\"cat\", \"bench.json\"]\n",
    )?;
    git(repo, &["add", "."]);
    git(repo, &["commit", "-qm", "base"]);

    let unseeded = asymptote(repo, &["check", "--root", "my project", "--tool", "bench"]);
    assert!(!unseeded.status.success(), "unseeded perf fails");
    assert!(
        String::from_utf8_lossy(&unseeded.stdout)
            .contains("seed with `asymptote up --root 'my project' --reason <why> --tool bench`"),
        "root with spaces is single-quoted: {}",
        said(&unseeded)
    );
    Ok(())
}

#[test]
fn github_annotation_includes_stdout_regression_after_noisy_build()
-> Result<(), Box<dyn std::error::Error>> {
    let scene = init_repo();
    let repo = scene.path();
    std::fs::write(
        repo.join("asymptote.toml"),
        r#"[[tools]]
id = "component-timings"
groups = ["test"]
run = ["sh", "timings.sh"]
"#,
    )?;
    std::fs::write(
        repo.join("timings.sh"),
        r#"i=0
while [ "$i" -lt 35 ]; do
    echo "Compiling crate $i" >&2
    i=$((i + 1))
done
echo 'REGRESSION pkg/example probe/case.toml operation wall_ns +30%'
exit 1
"#,
    )?;
    git(repo, &["add", "."]);
    git(repo, &["commit", "-qm", "base"]);
    let output = asymptote(repo, &["check", "--format", "github"]);
    assert_eq!(output.status.code(), Some(2_i32), "{}", said(&output));
    let stdout = String::from_utf8(output.stdout)?;
    let annotation = stdout
        .lines()
        .find(|line| line.starts_with("::error "))
        .ok_or("missing GitHub error")?;
    assert!(
        annotation.starts_with("::error title=component-timings failed (exit 1)::[stderr]%0A"),
        "{annotation}"
    );
    assert!(annotation.ends_with("Compiling crate 34%0A[stdout]%0AREGRESSION pkg/example probe/case.toml operation wall_ns +30%25"), "{annotation}");
    assert_eq!(annotation.split("%0A").count(), 20_usize);
    let stderr = String::from_utf8(output.stderr)?;
    assert!(
        stderr.contains("[asymptote] start component-timings\n")
            && stderr.contains("[asymptote] done  component-timings (")
            && stderr.contains("s, exit 1)\n"),
        "failing tool reports start and exit code on stderr: {stderr}"
    );
    Ok(())
}

#[test]
fn non_tty_progress_streams_to_stderr_honors_quiet_and_keeps_stdout_clean()
-> Result<(), Box<dyn std::error::Error>> {
    let scene = init_repo();
    let repo = scene.path();
    std::fs::write(repo.join("clean.sarif"), CLEAN)?;
    std::fs::write(
        repo.join("asymptote.toml"),
        "[[tools]]\nid = \"alpha\"\ngroups = [\"lint\"]\noutput = \"sarif\"\nrun = [\"cat\", \"clean.sarif\"]\n\n[[tools]]\nid = \"beta\"\ngroups = [\"lint\"]\nrun = [\"sh\", \"-c\", \"exit 0\"]\n",
    )?;
    git(repo, &["add", "."]);
    git(repo, &["commit", "-qm", "base"]);

    // `--format github` streams live per-tool start/done lines on non-TTY stderr; stdout stays clean.
    let github = asymptote(repo, &["check", "--format", "github"]);
    assert!(github.status.success(), "{}", said(&github));
    assert!(
        github.stdout.is_empty(),
        "clean github check stdout must remain empty: {}",
        String::from_utf8_lossy(&github.stdout)
    );
    let github_err = String::from_utf8(github.stderr)?;
    assert!(
        github_err.contains("[asymptote] start alpha\n"),
        "missing alpha start on stderr: {github_err}"
    );
    assert!(
        github_err.contains("[asymptote] done  alpha (") && github_err.contains("s, ok)\n"),
        "missing alpha done on stderr: {github_err}"
    );
    assert!(
        github_err.contains("[asymptote] start beta\n"),
        "missing beta start on stderr: {github_err}"
    );
    assert!(
        github_err.contains("[asymptote] done  beta ("),
        "missing beta done on stderr: {github_err}"
    );

    // Parallel `--format json --jobs 2` emits live lines on stderr while stdout stays valid JSON.
    let json = asymptote(repo, &["check", "--format", "json", "--jobs", "2"]);
    assert!(json.status.success(), "{}", said(&json));
    let parsed: serde_json::Value = serde_json::from_slice(&json.stdout)?;
    assert_eq!(
        parsed
            .get("tools")
            .and_then(serde_json::Value::as_array)
            .map(Vec::len),
        Some(2_usize),
        "json stdout stays intact"
    );
    let json_err = String::from_utf8(json.stderr)?;
    assert!(
        json_err.contains("[asymptote] start alpha\n")
            && json_err.contains("[asymptote] start beta\n")
            && json_err.contains("[asymptote] done  alpha (")
            && json_err.contains("[asymptote] done  beta ("),
        "parallel check emits start/done on stderr: {json_err}"
    );

    // `--quiet` suppresses all live progress lines on stderr and writes nothing to stdout.
    let quiet = asymptote(repo, &["check", "--quiet", "--jobs", "2"]);
    assert!(quiet.status.success(), "{}", said(&quiet));
    assert!(quiet.stdout.is_empty(), "quiet stdout must be empty");
    assert!(
        quiet.stderr.is_empty(),
        "quiet stderr must suppress progress: {}",
        String::from_utf8_lossy(&quiet.stderr)
    );
    Ok(())
}

fn verify_plan_hints(repo: &std::path::Path) {
    // `up` before `check` suggests `asymptote check --root sub/proj`.
    let up_before = asymptote(
        repo,
        &[
            "up", "--root", "sub/proj", "--tool", "bench", "--reason", "seed",
        ],
    );
    assert!(!up_before.status.success(), "up before check must fail");
    assert!(
        said(&up_before).contains("run `asymptote check --root sub/proj`"),
        "remedy includes --root: {}",
        said(&up_before)
    );

    // `check --plan` with non-default root prints the summary footer and JSON counts.
    let plan = asymptote(
        repo,
        &["check", "--root", "sub/proj", "--tool", "bench", "--plan"],
    );
    assert!(plan.status.success(), "{}", said(&plan));
    assert_eq!(
        String::from_utf8_lossy(&plan.stdout),
        "SKIP lint (outside --tool)\nRUN  bench (untargeted)\n1 to run, 1 skipped\n",
        "plan footer shows 1 to run, 1 skipped"
    );
}
