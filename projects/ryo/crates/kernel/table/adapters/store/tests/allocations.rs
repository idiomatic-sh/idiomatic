//! Run each DHAT observation in a fresh process with a single libtest worker.
#![cfg(test)]

use ryo_store as subject;
use ryo_store::{column_pool, tables};
#[path = "support/worker/builder.rs"]
mod worker_builder;

#[path = "support/shape/builder.rs"]
mod shape_builder;
#[path = "suites/allocations.rs"]
mod suites;

#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

/// Returns total heap blocks allocated since profiler startup.
fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

/// Returns total heap bytes allocated since profiler startup.
fn bytes() -> u64 {
    dhat::HeapStats::get().total_bytes
}

/// Returns currently retained heap bytes.
fn live_bytes() -> usize {
    dhat::HeapStats::get().curr_bytes
}

/// Spawns an isolated single-threaded subprocess for one allocation test, or runs inline when already isolated.
fn isolated(qualified: &str) -> bool {
    let (_, name) = qualified.split_once("::").expect("libtest module name");
    let exact = ["--exact", name, "--test-threads=1", "--nocapture"];
    if std::env::args().skip(1).eq(exact) {
        return true;
    }
    let output = std::process::Command::new(std::env::current_exe().expect("test executable"))
        .args(exact)
        .output()
        .expect("run isolated allocation test");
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
        std::io::Write::write_all(&mut std::io::stdout().lock(), &output.stdout)
            .expect("report isolated observation");
    }
    false
}
