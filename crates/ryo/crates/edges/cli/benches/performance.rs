//! Divan benchmarks for `idiomatic-sh-ryo` driving the public `ryo_cli::resources::run` entry
//! over generated inputs for `query run` and `query validate`.

use divan::{Bencher, black_box};
use instrumentation::Off;
use ryo_cli::resources::{CommandLine, run};
use ryo_language::RootPath;
use ryo_query::WorkerCount;
use std::ffi::OsString;

/// Query used for `query run` and `query validate` benchmarks.
const FUNCTION_QUERY: &str =
    "let f = select name, file, span from \"function\"; emit f subject file key(span);";

/// Builds a temporary directory containing `count` synthetic Rust files.
fn generated_repo(count: usize) -> Option<tempfile::TempDir> {
    let dir = tempfile::tempdir().ok()?;
    for idx in 0_usize..count {
        let path = dir.path().join(format!("mod_{idx:03}.rs"));
        std::fs::write(&path, format!("pub fn item_{idx}() -> usize {{ {idx} }}\n")).ok()?;
    }
    Some(dir)
}

/// Benchmarks `query run` through `resources::run` over 4 and 16 generated files.
#[divan::bench(args = [4_usize, 16_usize])]
fn query_run_entry(bencher: Bencher<'_, '_>, count: usize) {
    let Some(dir) = generated_repo(count) else {
        return;
    };
    let root_text = dir.path().to_string_lossy().into_owned();
    let args = vec![
        OsString::from("ryo"),
        OsString::from("query"),
        OsString::from("run"),
        OsString::from("--quiet"),
        OsString::from("--root"),
        OsString::from(&root_text),
        OsString::from("--text"),
        OsString::from(FUNCTION_QUERY),
    ];
    let here = RootPath::from(root_text);
    bencher.bench_local(|| {
        black_box(run(
            here.clone(),
            WorkerCount::from(1_u32),
            CommandLine(args.clone()),
            Off,
        ))
    });
}

/// Benchmarks `query validate` through `resources::run` over 1 and 4 repeated queries.
#[divan::bench(args = [1_usize, 4_usize])]
fn query_validate_entry(bencher: Bencher<'_, '_>, repeats: usize) {
    let args = vec![
        OsString::from("ryo"),
        OsString::from("query"),
        OsString::from("validate"),
        OsString::from("--quiet"),
        OsString::from("--text"),
        OsString::from(FUNCTION_QUERY),
    ];
    let here = RootPath::from(".".to_owned());
    bencher.bench_local(|| {
        for _ in 0_usize..repeats {
            let _code = black_box(run(
                here.clone(),
                WorkerCount::from(1_u32),
                CommandLine(args.clone()),
                Off,
            ));
        }
    });
}

fn main() {
    divan::main();
}
