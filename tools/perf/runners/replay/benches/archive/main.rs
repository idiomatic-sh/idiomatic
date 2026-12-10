//! Build the archived tree pricing arm or compare the recorded Python file on both implementations.

mod catalog;
mod file;
mod growth;
mod process;

use std::{env, io, io::Write as _, path::Path, process::ExitCode};

/// Cargo starts a bench in the owning package. Resolve the project from its manifest.
fn run() -> io::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../..")
        .canonicalize()?;
    let mut args: Vec<_> = env::args_os().skip(1).collect();
    if args.last().is_some_and(|arg| arg == "--bench") {
        drop(args.pop());
    }
    match args.as_slice() {
        [] => writeln!(
            io::stdout().lock(),
            "Archive operations: build, build-relations, build-operators or build-ryoql NEW_DIRECTORY, compare-python ORIGINAL_CHECKOUT CPU CACHE, derive-relations CASE_DIRECTORY ORIGINAL_METADATA TREE_CAPTURE SYMBOL_CAPTURE"
        ),
        [operation, dest] if operation == "build-operators" => {
            growth::operators(&root, Path::new(dest))
        }
        [operation, dest] if operation == "build-relations" => {
            growth::relations(&root, Path::new(dest))
        }
        [operation, dest] if operation == "build-ryoql" => growth::ryoql(&root, Path::new(dest)),
        [operation, directory, metadata, tree, symbols] if operation == "derive-relations" => {
            catalog::derive(
                Path::new(directory),
                Path::new(metadata),
                Path::new(tree),
                Path::new(symbols),
            )
            .map_err(|error| io::Error::other(error.to_string()))
        }
        [operation, dest] if operation == "build" => growth::build(&root, Path::new(dest)),
        [operation, fork, cpu, cache] if operation == "compare-python" => {
            file::compare(&root, Path::new(fork), cpu, Path::new(cache))
        }
        _ => Err(io::Error::other(
            "unknown archive operation or malformed arguments",
        )),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            drop(writeln!(io::stderr().lock(), "{problem}"));
            ExitCode::FAILURE
        }
    }
}
