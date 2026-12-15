//! Public domain allocations.
use dhat::Alloc;
use std::io::{Error, Result as IoResult, Write};
use std::process::Command;
#[global_allocator]
static ALLOCATOR: Alloc = Alloc;

/// Give the process-wide profiler a single workload.
fn isolated(qualified: &str) -> IoResult<bool> {
    let (_, name) = qualified
        .split_once("::")
        .ok_or_else(|| Error::other("missing libtest module name"))?;
    let exact = ["--exact", name, "--test-threads=1", "--nocapture"];
    if std::env::args().skip(1).eq(exact) {
        return Ok(true);
    }
    let output = Command::new(std::env::current_exe()?)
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
        Write::write_all(&mut std::io::stdout().lock(), &output.stdout)?;
    }
    Ok(false)
}

#[path = "suites/allocations.rs"]
mod suites;
