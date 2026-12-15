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
    ($(fn $name:ident() { $workload:ident($($argument:literal),*); })+) => {
        $(fn $name() { $workload($($argument),*); })+
        /// One entry per declared case, qualified like Rust's test names.
        pub(crate) const ALLOCATION_CASES: &[(&str, fn())] = &[
            $((concat!(module_path!(), "::", stringify!($name)), $name)),+
        ];
    };
}

/// Cargo passes substring selectors and exclusions to each test binary.
#[derive(Default, Debug, PartialEq, Eq)]
struct Selection {
    /// Exact matching applies to both positional names and exclusions.
    exact: bool,
    /// Include a case that matches at least one positional filter.
    filters: Vec<String>,
    /// Exclude matching substrings even when also selected explicitly.
    skip: Vec<String>,
    /// Forward the successful child's output when explicitly requested.
    show: bool,
}

impl Selection {
    /// Apply Cargo filters and exclusions to one discovered test.
    fn matches(&self, name: &str) -> bool {
        let matches = |text: &String| {
            if self.exact {
                name == text
            } else {
                name.contains(text)
            }
        };
        (self.filters.is_empty() || self.filters.iter().any(matches))
            && !self.skip.iter().any(matches)
    }
}

/// Supported allocation execution and discovery modes.
#[derive(Debug, PartialEq, Eq)]
enum Request {
    /// All non-ignored cases.
    List(Selection),
    /// Empty discovery response, since no cases can be ignored.
    Ignored,
    /// Run one isolated case.
    Exact(String),
    /// Dispatch each declared case to a fresh process.
    Suite(Selection),
}

/// Scheduling hints are validated, but each selected measurement stays isolated.
fn option(selected: &mut Selection, key: &str, value: &str) -> io::Result<()> {
    match key {
        "--skip" if !value.is_empty() && !value.starts_with('-') => {
            selected.skip.push(value.to_owned());
        }
        "--color" if matches!(value, "auto" | "always" | "never") => {}
        "--test-threads" if value.parse::<std::num::NonZeroUsize>().is_ok() => {}
        _ => {
            return Err(io::Error::other(format!(
                "invalid allocation option {key}={value}"
            )));
        }
    }
    Ok(())
}

/// Validate all CLI arguments before listing or running any cases.
fn parse(
    args: &[String],
    child: Option<&str>,
    index: &BTreeMap<&str, fn()>,
) -> io::Result<Request> {
    // Only the suite controller sets this marker. Never treat a broken child
    // invocation as an unmatched Cargo filter or recursively launch a suite.
    if let Some(expected) = child {
        if args != ["--exact", expected, "--nocapture"] {
            return Err(io::Error::other("invalid allocation child selection"));
        }
        return Ok(Request::Exact(expected.to_owned()));
    }
    let mut flags = args.iter().map(String::as_str).peekable();
    let mut list = false;
    let mut ignored = None;
    let mut selected = Selection::default();
    let mut terse = false;
    while let Some(arg) = flags.next() {
        match arg {
            "--list" if !list => list = true,
            "--ignored" if ignored.is_none() => ignored = Some(true),
            "--include-ignored" if ignored.is_none() => ignored = Some(false),
            "--format" if !terse && flags.next_if_eq(&"terse").is_some() => terse = true,
            "--format=terse" if !terse => terse = true,
            "--exact" if !selected.exact => selected.exact = true,
            "--nocapture" | "--no-capture" | "--show-output" => selected.show = true,
            "--quiet" | "-q" | "--test" => {}
            "--skip" | "--color" | "--test-threads" => {
                let value = flags
                    .next()
                    .ok_or_else(|| io::Error::other(format!("missing {arg} value")))?;
                option(&mut selected, arg, value)?;
            }
            text if text.starts_with("--") && text.contains('=') => {
                let (key, value) = text
                    .split_once('=')
                    .ok_or_else(|| io::Error::other("missing option value"))?;
                option(&mut selected, key, value)?;
            }
            text if !text.starts_with('-') && !text.is_empty() => {
                selected.filters.push(text.to_owned());
            }
            _ => {
                return Err(io::Error::other(format!(
                    "unsupported allocation argument {arg:?}"
                )));
            }
        }
    }
    if ignored.unwrap_or(false) {
        return Ok(Request::Ignored);
    }
    if list {
        return Ok(Request::List(selected));
    }
    if selected.exact
        && let [name] = selected.filters.as_slice()
        && selected.matches(name)
        && index.contains_key(name.as_str())
    {
        return Ok(Request::Exact(name.clone()));
    }
    Ok(Request::Suite(selected))
}

/// A group is generated by one case declaration in a suite module.
pub(super) type Group<'a> = &'a [(&'a str, fn())];

/// Strip only the target prefix and require unique test identities.
fn index<'a>(groups: &[Group<'a>]) -> io::Result<BTreeMap<&'a str, fn()>> {
    let mut names = BTreeMap::new();
    if groups.iter().any(|group| group.is_empty()) {
        return Err(io::Error::other("empty allocation group"));
    }
    for &(path, run) in groups.iter().copied().flatten() {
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
pub(super) fn run_child(
    mut command: Command,
    name: &str,
    show: bool,
    out: &mut impl io::Write,
) -> io::Result<()> {
    let output = command
        .env("RYO_ALLOCATION_CHILD", name)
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
    if show {
        out.write_all(&output.stdout)?;
        io::stderr().lock().write_all(&output.stderr)
    } else {
        writeln!(out, "{receipt}")
    }
}

/// Run the cases declared by [`allocation_cases!`] with libtest-compatible discovery.
///
/// Nextest already launches an isolated process for each exact case. Cargo's
/// whole-suite invocation must also isolate cases because DHAT is process-wide.
///
/// # Errors
/// Reject invalid selections, missing cases, failed children and broken output.
pub fn run_allocations(groups: &[Group<'_>]) -> io::Result<()> {
    let child = std::env::var("RYO_ALLOCATION_CHILD");
    let target = match &child {
        Ok(name) => Some(name.as_str()),
        Err(std::env::VarError::NotPresent) => None,
        Err(std::env::VarError::NotUnicode(_)) => {
            return Err(io::Error::other("invalid allocation child name"));
        }
    };
    if let Err(error) = dispatch(groups, std::env::args().skip(1), target, io::stdout()) {
        if writeln!(io::stderr().lock(), "{error}").is_err() {
            return Err(error);
        }
        return Err(io::Error::other("allocation runner failed"));
    }
    Ok(())
}

/// Keep output outside the observation window and test discovery independently.
pub(super) fn dispatch(
    groups: &[Group<'_>],
    args: impl IntoIterator<Item = String>,
    child: Option<&str>,
    mut output: impl io::Write,
) -> io::Result<()> {
    let index = index(groups)?;
    let args: Vec<_> = args.into_iter().collect();
    match parse(&args, child, &index)? {
        Request::List(selected) => {
            for name in index.keys().filter(|name| selected.matches(name)) {
                writeln!(output, "{name}: test")?;
            }
        }
        Request::Ignored => {}
        Request::Exact(name) => {
            let run = index
                .get(name.as_str())
                .ok_or_else(|| io::Error::other(format!("no allocation case {name:?}")))?;
            run();
            writeln!(output, "test {name} ... ok")?;
        }
        Request::Suite(selected) => {
            let mut passed = 0_usize;
            let mut failures = Vec::new();
            let executable = std::env::current_exe()?;
            for name in index.keys().filter(|name| selected.matches(name)) {
                match run_child(Command::new(&executable), name, selected.show, &mut output) {
                    Ok(()) => passed += 1,
                    Err(error) => failures.push(error.to_string()),
                }
            }
            if !failures.is_empty() {
                return Err(io::Error::other(format!(
                    "{}\ntest result: FAILED. {passed} passed; {} failed",
                    failures.join("\n"),
                    failures.len()
                )));
            }
            writeln!(output, "test result: ok. {passed} passed; 0 failed")?;
        }
    }
    Ok(())
}
