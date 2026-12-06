//! Run each DHAT observation in a fresh process with a single libtest worker.
#![cfg(test)]
mod suites {
    mod row_key {
        mod allocations;
    }
    mod table {
        mod allocations;
    }
}
mod support {
    pub(crate) mod tables {
        pub(crate) mod fake;
    }
}
#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;
fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}
fn isolated(qualified: &str) -> bool {
    let (_, name) = qualified.split_once("::").expect("libtest module name");
    if std::env::var("RYO_DHAT_TEST").as_deref() == Ok(name) {
        return true;
    }
    let output = std::process::Command::new(std::env::current_exe().expect("test executable"))
        .args(["--exact", name, "--test-threads=1", "--nocapture"])
        .env("RYO_DHAT_TEST", name)
        .output()
        .expect("run isolated allocation test");
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    print!("{}", String::from_utf8_lossy(&output.stdout));
    false
}
