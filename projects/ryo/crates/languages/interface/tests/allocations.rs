//! Run each DHAT observation in a fresh process with a single libtest worker.
// Required so `clippy.toml`'s `allow-*-in-tests` rules apply to this integration test crate root.
#![cfg(test)]

use ryo_language as subject;

#[path = "support/tables/fake.rs"]
mod store_table;
#[path = "suites/allocations.rs"]
mod suites;

#[path = "support/catalog/builder.rs"]
mod catalog;
use catalog::catalog_shape;

/// Counts every heap allocation inside this isolated allocation test process.
#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

/// Returns total heap blocks allocated since profiler startup.
fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

/// Returns currently retained heap bytes.
fn live_bytes() -> usize {
    dhat::HeapStats::get().curr_bytes
}

/// Spawns an isolated single-threaded subprocess for one allocation test, or runs inline when already isolated.
fn isolated(qualified: &str) -> bool {
    let (_, name) = qualified.split_once("::").expect("libtest module name");
    let args: Vec<String> = std::env::args().skip(1_usize).collect();
    let exact_flag = args.iter().any(|arg| arg == "--exact");
    let single_thread = args.iter().any(|arg| arg == "--test-threads=1")
        || args
            .windows(2_usize)
            .any(|pair| matches!(pair, [flag, value] if flag == "--test-threads" && value == "1"));
    let targets_self = args.iter().any(|arg| arg == name);
    if exact_flag && single_thread && targets_self {
        return true;
    }
    let exact = ["--exact", name, "--test-threads=1", "--nocapture"];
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
        String::from_utf8_lossy(&output.stderr),
    );
    if std::env::args().any(|arg| arg == "--nocapture") {
        std::io::Write::write_all(&mut std::io::stdout().lock(), &output.stdout)
            .expect("report isolated observation");
    }
    false
}

#[path = "support/trees/builder.rs"]
mod fixture_trees;
