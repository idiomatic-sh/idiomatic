//! Run each DHAT allocation observation in a fresh process with a single libtest worker.
#![cfg(test)]
use dhat::{Alloc, HeapStats, Profiler};
use ryo_engine as subject;
use std::io::Write;
use std::process::Command;

#[path = "support/completeness/builder.rs"]
mod completeness_builder;

#[path = "support/tables/fake.rs"]
mod fake_store;
#[path = "support/graph/builder.rs"]
mod graph;
#[path = "support/prepare/builder.rs"]
mod prepare;
#[path = "support/scan_worker/builder.rs"]
mod scan_worker;
#[path = "support/scan_measure/builder.rs"]
mod scan_measure;
#[path = "support/worker/builder.rs"]
mod workers;

#[path = "support/programs/builder.rs"]
mod program_builder;
#[path = "support/project/fake.rs"]
mod project_fixture;
#[path = "support/scan/builder.rs"]
mod scan_builder;
#[path = "support/screen/fake.rs"]
mod screen_fixture;
#[path = "suites/allocations.rs"]
mod suites;
#[path = "support/walk/fake.rs"]
mod walk_fixture;

/// Counts every heap allocation inside this isolated allocation test process.
#[global_allocator]
static ALLOC: Alloc = Alloc;

/// Returns total heap blocks allocated since profiler startup.
fn blocks() -> u64 {
    HeapStats::get().total_blocks
}

/// Returns currently retained heap bytes.
fn live_bytes() -> usize {
    HeapStats::get().curr_bytes
}

/// Keeps the active DHAT profiler alive and emits one deterministic BMF record when a test succeeds.
struct DhatGuard(&'static str, Profiler);

impl Drop for DhatGuard {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let stats = HeapStats::get();
            let line = format!(
                "\nRYO_DHAT_BMF\t{}\ttotal-blocks={}\tmax-bytes={}\n",
                self.0, stats.total_blocks, stats.max_bytes,
            );
            let _written = Write::write_all(&mut std::io::stdout().lock(), line.as_bytes());
        }
    }
}

/// Start an isolated DHAT testing profiler that reports deterministic `total-blocks` and `max-bytes`.
fn profile(benchmark: &'static str) -> DhatGuard {
    DhatGuard(benchmark, Profiler::builder().testing().build())
}

/// Spawns an isolated single-threaded subprocess for one allocation test, or runs inline when already isolated.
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
        String::from_utf8_lossy(&output.stderr),
    );
    if std::env::args().any(|arg| arg == "--nocapture") {
        Write::write_all(&mut std::io::stdout().lock(), &output.stdout)
            .expect("report isolated observation");
    }
    false
}
