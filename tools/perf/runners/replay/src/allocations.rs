//! Run one process-wide allocation measurement without a concurrent libtest controller.
use std::collections::BTreeMap;
use std::io::{self, Write as _};
use std::process::Command;

/// Declare the executable allocation cases in this module. The names used by
/// discovery and dispatch both come from the function declarations themselves.
///
/// A case has no arguments or return value and must panic on failure.
#[macro_export]
macro_rules! allocation_cases {
    ($(fn $name:ident() $body:block)+) => {
        $(fn $name() $body)+
        /// One entry per declared case, qualified like Rust's test names.
        pub(crate) const ALLOCATION_CASES: &[(&str, fn())] = &[
            $((concat!(module_path!(), "::", stringify!($name)), $name)),+
        ];
    };
}

/// Supported allocation execution and discovery modes.
#[derive(Debug, PartialEq, Eq)]
enum Request {
    /// All non-ignored cases.
    List,
    /// Empty discovery response, since no cases can be ignored.
    Ignored,
    /// Run one isolated case.
    Exact(String),
    /// Dispatch each declared case to a fresh process.
    Suite,
}

/// Validate all CLI arguments before listing or running any cases.
fn parse(args: &[String]) -> io::Result<Request> {
    let mut flags = args.iter().map(String::as_str).peekable();
    let mut exact = false;
    let mut list = false;
    let mut ignored = false;
    let mut name = None;
    let mut terse = false;
    while let Some(arg) = flags.next() {
        match arg {
            "--list" if !list => list = true,
            "--ignored" if !ignored => ignored = true,
            "--format" if !terse && flags.next_if_eq(&"terse").is_some() => terse = true,
            "--exact" if !exact => exact = true,
            "--test-threads=1" | "--nocapture" | "--no-capture" | "--quiet" => {}
            text if !text.starts_with('-') && !text.is_empty() && name.is_none() => {
                name = Some(text.to_owned());
            }
            _ => {
                return Err(io::Error::other(format!(
                    "unsupported allocation argument {arg:?}"
                )));
            }
        }
    }
    if terse && !list {
        return Err(io::Error::other("--format terse requires --list"));
    }
    match (list, ignored, exact, name) {
        (true, false, false, None) => Ok(Request::List),
        (true, true, false, None) => Ok(Request::Ignored),
        (false, false, true, Some(target)) => Ok(Request::Exact(target)),
        (false, false, false, None) => Ok(Request::Suite),
        _ => Err(io::Error::other(
            "expected --list, --exact <case> or a complete allocation suite",
        )),
    }
}

/// Strip only the target prefix and require unique test identities.
fn index<'a>(cases: &'a [(&str, fn())]) -> io::Result<BTreeMap<&'a str, fn()>> {
    let mut names = BTreeMap::new();
    for &(path, run) in cases {
        let (_, name) = path
            .split_once("::")
            .ok_or_else(|| io::Error::other("unqualified allocation case"))?;
        if name.is_empty() || names.insert(name, run).is_some() {
            return Err(io::Error::other(format!(
                "invalid or duplicate allocation case {name:?}"
            )));
        }
    }
    if names.is_empty() {
        return Err(io::Error::other("empty allocation suite"));
    }
    Ok(names)
}

/// Verify both process exit and the completion line emitted after the case returns.
fn run_child(name: &str) -> io::Result<()> {
    let output = Command::new(std::env::current_exe()?)
        .args(["--exact", name, "--nocapture"])
        .output()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let receipt = format!("test {name} ... ok");
    if !output.status.success() || stdout.lines().last() != Some(receipt.as_str()) {
        return Err(io::Error::other(format!(
            "allocation case {name} did not complete ({})\n{stdout}\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    io::stdout().lock().write_all(&output.stdout)?;
    io::stderr().lock().write_all(&output.stderr)
}

/// Run the cases declared by [`allocation_cases!`] with libtest-compatible discovery.
///
/// Nextest already launches an isolated process for each exact case. Cargo's
/// whole-suite invocation must also isolate cases because DHAT is process-wide.
///
/// # Errors
/// Reject invalid selections, missing cases, failed children and broken output.
pub fn run_allocations(
    cases: &[(&str, fn())],
    args: impl IntoIterator<Item = String>,
) -> io::Result<()> {
    let index = index(cases)?;
    let args: Vec<_> = args.into_iter().collect();
    match parse(&args)? {
        Request::List => {
            let mut out = io::stdout().lock();
            for name in index.keys() {
                writeln!(out, "{name}: test")?;
            }
        }
        Request::Ignored => {}
        Request::Exact(name) => {
            let run = index
                .get(name.as_str())
                .ok_or_else(|| io::Error::other(format!("no allocation case {name:?}")))?;
            run();
            writeln!(io::stdout().lock(), "test {name} ... ok")?;
        }
        Request::Suite => {
            for name in index.keys() {
                run_child(name)?;
            }
            writeln!(
                io::stdout().lock(),
                "test result: ok. {} passed; 0 failed",
                index.len()
            )?;
        }
    }
    Ok(())
}
