//! Public domain allocations.
#[global_allocator]
static ALLOCATOR: dhat::Alloc = dhat::Alloc;

/// Give the process-wide profiler a single workload.
fn isolated(qualified: &str) -> std::io::Result<bool> {
    let (_, name) = qualified
        .split_once("::")
        .ok_or_else(|| std::io::Error::other("missing libtest module name"))?;
    let exact = ["--exact", name, "--test-threads=1", "--nocapture"];
    if std::env::args().skip(1).eq(exact) {
        return Ok(true);
    }
    let output = std::process::Command::new(std::env::current_exe()?)
        .args(exact)
        .output()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success()
            && stdout
                .lines()
                .any(|line| line.starts_with("test result: ok. 1 passed;")),
        "{}\n{}",
        stdout,
        String::from_utf8_lossy(&output.stderr)
    );
    if std::env::args().any(|arg| arg == "--nocapture") {
        std::io::Write::write_all(&mut std::io::stdout().lock(), &output.stdout)?;
    }
    Ok(false)
}

#[path = "suites/allocations.rs"]
mod suites;
