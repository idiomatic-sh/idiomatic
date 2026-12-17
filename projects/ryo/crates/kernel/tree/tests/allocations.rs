//! Run each DHAT observation in a fresh process with a single libtest worker.
#![cfg(test)]
use dhat::{Alloc, HeapStats};
use instrumentation::Instruments;
use ryo_table::row_lookup::types::IndexSpare;
use ryo_tree::trees::interface::TreesServicePort;
use std::io::Write;
use std::process::Command;
#[path = "support/tree_read/builder.rs"]
mod builder;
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

/// Bind the tree and both lazy offset indexes to one test worker.
pub(crate) fn trees<I>(kit: I) -> impl TreesServicePort
where
    I: Instruments,
{
    let indexes = ryo_table::row_lookup::factory::new(kit.clone(), IndexSpare::default());
    let lookup = ryo_tree::tree_lookup::factory::new(
        kit.clone(),
        indexes,
        ryo_tree::numbering::factory::new(kit.clone()),
        ryo_tree::tree_text::factory::new(kit.clone()),
    );
    let cursor = kit.clone();
    ryo_tree::factory::new(
        kit.clone(),
        lookup.clone(),
        move || {
            ryo_tree::tree_read::factory::new(
                kit.clone(),
                ryo_tree::numbering::factory::new(kit.clone()),
                lookup.clone(),
                ryo_tree::tree_write::factory::new(kit.clone()),
            )
        },
        move || ryo_tree::locate::factory::new(cursor.clone()),
    )
}
