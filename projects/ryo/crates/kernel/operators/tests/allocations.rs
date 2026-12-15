//! Isolated heap measurements of warm operator workers.
#![cfg(test)]

#[global_allocator]
static ALLOCATOR: dhat::Alloc = dhat::Alloc;

#[path = "support/run/builder.rs"]
mod builder;
#[path = "support/run/graph_allocations.rs"]
mod graph_allocations;
#[path = "support/run/row_allocations.rs"]
mod row_allocations;
#[path = "suites/allocations.rs"]
mod suites;
#[path = "support/tables/fake.rs"]
mod tables;

/// Run the exact case alone so sibling libtest threads cannot affect process-wide DHAT counters.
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
