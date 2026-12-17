//! Run each DHAT observation in a fresh process with a single libtest worker.
#![cfg(test)]
use dhat::{Alloc, HeapStats};
use std::io::Write;
use std::process::Command;
#[path = "support/expansion/builder.rs"]
mod builder;
#[path = "support/typing/builder.rs"]
mod graph;
#[path = "support/expansion/fixtures.rs"]
mod inputs;
#[path = "suites/allocations.rs"]
mod suites;
#[global_allocator]
static ALLOC: Alloc = Alloc;
fn blocks() -> u64 {
    HeapStats::get().total_blocks
}
fn live_bytes() -> usize {
    HeapStats::get().curr_bytes
}
fn isolated(qualified: &str) -> bool {
    let (_, name) = qualified.split_once("::").expect("libtest module name");
    let exact = ["--exact", name, "--test-threads=1", "--nocapture"];
    if std::env::args().skip(1).eq(exact) {
        return true;
    }
    let output = Command::new(std::env::current_exe().expect("test executable"))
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
        Write::write_all(&mut std::io::stdout().lock(), &output.stdout)
            .expect("report isolated observation");
    }
    false
}
