//! Isolated heap measurements of warm operator workers.
#![cfg(test)]
use dhat::Alloc;
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::Mutex;

#[global_allocator]
static ALLOCATOR: Alloc = Alloc;

#[path = "support/file_loans/factory.rs"]
mod file_loans;
#[path = "support/graph_allocations/factory.rs"]
mod graph_allocations;
#[path = "support/kernel/factory.rs"]
mod kernel_fixture;
#[path = "support/producer/factory.rs"]
mod producer;
#[path = "support/row_allocations/factory.rs"]
mod row_allocations;
#[path = "support/run/factory.rs"]
mod run_factory;
#[path = "support/scalar_selection/fixtures.rs"]
mod scalar_fixtures;
#[path = "support/span_budget/recorder.rs"]
mod span_budget;
#[path = "support/stops/factory.rs"]
mod stops;
#[path = "suites/allocations.rs"]
mod suites;
#[path = "support/prefix/factory.rs"]
mod syntax;
#[path = "support/tables/fake.rs"]
mod tables;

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
