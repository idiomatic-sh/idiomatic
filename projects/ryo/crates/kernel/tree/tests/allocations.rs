//! Run each DHAT observation in a fresh process with a single libtest worker.
#![cfg(test)]
#[path = "support/tree_read/builder.rs"]
mod builder;
#[path = "suites/allocations.rs"]
mod suites;
#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;
fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}
fn live_bytes() -> usize {
    dhat::HeapStats::get().curr_bytes
}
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

/// Bind the tree and both lazy offset indexes to one test worker.
pub(crate) fn trees<I>(kit: I) -> impl TreesServicePort
where
    I: instrumentation::Instruments,
{
    use ryo_table::table::interface::TableServicePort as _;
    let service = ryo_table::factory::new(
        kit.clone(),
        ryo_table::row_lookup::types::IndexSpare::default(),
    );
    ryo_tree::factory::new(kit, service.row_lookup())
}

use ryo_tree::trees::interface::TreesServicePort;
