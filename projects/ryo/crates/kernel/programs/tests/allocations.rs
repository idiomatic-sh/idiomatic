//! Isolated heap measurements of program construction and publication.
#![cfg(test)]
use dhat::Alloc;
use std::io::Write;
use std::process::Command;
use std::process::Stdio;
use std::sync::Mutex;

#[global_allocator]
static ALLOCATOR: Alloc = Alloc;

#[path = "support/instruments/fixtures.rs"]
mod fixtures;
#[path = "support/instruments/recorder.rs"]
mod recorder;
#[path = "suites/allocations.rs"]
mod suites;
/// Run the exact case alone so sibling libtest threads cannot affect process-wide DHAT counters.
fn isolated(qualified: &str) -> bool {
    // Serialize only the children. Keeping the parent harness out of each
    // recording also excludes allocations made by its other test threads.
    static SESSION: Mutex<()> = Mutex::new(());
    let (_, name) = qualified.split_once("::").expect("libtest module name");
    let exact = ["--exact", name, "--test-threads=1", "--nocapture"];
    if std::env::args().skip(1).eq(exact) {
        return true;
    }
    let guard = SESSION.lock().expect("exclusive child process");
    let output = Command::new(std::env::current_exe().expect("test executable"))
        .args(exact)
        .stderr(Stdio::inherit())
        .output()
        .expect("run isolated allocation test");
    drop(guard);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success()
            && stdout
                .lines()
                .any(|line| line.starts_with("test result: ok. 1 passed;")),
        "{name} did not complete exactly once ({status})\n{stdout}",
        status = output.status
    );
    if std::env::args().any(|arg| matches!(arg.as_str(), "--nocapture" | "--no-capture")) {
        Write::write_all(&mut std::io::stdout().lock(), &output.stdout)
            .expect("report isolated observation");
    }
    false
}

#[path = "support/selection/builder.rs"]
mod composition;

#[path = "support/graph/builder.rs"]
pub(crate) mod graph;

#[path = "support/prepare/builder.rs"]
mod prepare;
