//! Run one process-wide allocation measurement without a concurrent libtest controller.
use std::collections::BTreeMap;
use std::io::{self, Write as _};
use std::process::Command;

/// Structured marker prefix emitted by isolated DHAT allocation cases and parsed into BMF JSON.
const BMF_MARKER: &str = "RYO_DHAT_BMF";

/// Emit one deterministic DHAT heap measurement line for the isolated allocation runner.
///
/// Call after dropping the active `dhat::Profiler` so formatting and stdout I/O never
/// perturb measured heap counters.
pub fn emit_allocation_sample(
    benchmark: &str,
    max_bytes: usize,
    total_blocks: u64,
    total_bytes: u64,
) {
    let mut out = io::stdout().lock();
    drop(writeln!(
        out,
        "{BMF_MARKER}\t{benchmark}\tmax-bytes={max_bytes}\ttotal-blocks={total_blocks}\ttotal-bytes={total_bytes}"
    ));
}

/// Outcome accepted from an allocation workload declared via [`crate::allocation_cases!`].
pub trait AllocationOutcome {
    /// Complete the workload, panicking with a diagnostic message on error.
    fn finish(self);
}

impl AllocationOutcome for () {
    fn finish(self) {}
}

impl<E: std::fmt::Debug> AllocationOutcome for Result<(), E> {
    fn finish(self) {
        assert!(
            matches!(self, Ok(())),
            "allocation workload failed: {self:?}"
        );
    }
}

/// Declare the executable allocation cases in this module. The names used by
/// discovery and dispatch both come from the function declarations themselves.
///
/// A case returns `()` or `Result<(), E>` and fails on panic or `Err`.
#[macro_export]
macro_rules! allocation_cases {
    ($(fn $name:ident() { $workload:ident($($argument:literal),*); })+) => {
        $(fn $name() { $crate::AllocationOutcome::finish($workload($($argument),*)); })+
        /// One entry per declared case, qualified like Rust's test names.
        pub(crate) const ALLOCATION_CASES: &[(&str, fn())] = &[
            $((concat!(module_path!(), "::", stringify!($name)), $name)),+
        ];
    };
}

/// Deterministic DHAT heap counters collected from one isolated benchmark case.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct BmfSample {
    /// Peak live heap bytes observed during the measured window.
    max_bytes: u64,
    /// Total heap blocks allocated during the measured window.
    total_blocks: u64,
    /// Cumulative heap bytes allocated during the measured window.
    total_bytes: u64,
}

/// Cargo passes substring selectors and exclusions to each test or bench binary.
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
    /// Dispatch each declared case to a fresh process and report pass/fail.
    Suite(Selection),
    /// Dispatch each declared case to a fresh process and emit pure Asymptote BMF JSON.
    Bench(Selection),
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
    let mut bench = false;
    let mut ignored = None;
    let mut selected = Selection::default();
    let mut terse = false;
    while let Some(arg) = flags.next() {
        match arg {
            "--list" if !list => list = true,
            "--bench" if !bench => bench = true,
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
    if bench {
        return Ok(Request::Bench(selected));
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

/// Validate a benchmark key is non-empty, ASCII printable, and safe for unescaped JSON.
fn valid_benchmark_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| matches!(byte, b'!'..=b'~') && byte != b'"' && byte != b'\\')
}

/// Parse all `RYO_DHAT_BMF` records emitted by one isolated child process into `samples`.
pub(super) fn parse_bmf_samples(
    stdout: &str,
    case_name: &str,
    samples: &mut BTreeMap<String, BmfSample>,
) -> io::Result<usize> {
    let mut count = 0_usize;
    for raw_line in stdout.lines() {
        let line = raw_line.trim_end_matches('\r');
        let Some(rest) = line.strip_prefix(BMF_MARKER) else {
            continue;
        };
        let Some(payload) = rest.strip_prefix('\t') else {
            return Err(io::Error::other(format!(
                "malformed {BMF_MARKER} line in {case_name}: {line:?}"
            )));
        };
        let mut fields = payload.split('\t');
        let bench = fields.next().unwrap_or("");
        if !valid_benchmark_name(bench) {
            return Err(io::Error::other(format!(
                "invalid DHAT benchmark name {bench:?} in {case_name}"
            )));
        }
        let mut max_bytes = None;
        let mut total_blocks = None;
        let mut total_bytes = None;
        for field in fields {
            let (key, value) = field.split_once('=').ok_or_else(|| {
                io::Error::other(format!("invalid DHAT counter {bench}/{field:?}"))
            })?;
            let parsed = value.parse::<u64>().map_err(|_| {
                io::Error::other(format!("invalid DHAT counter value {bench}/{field:?}"))
            })?;
            let slot = match key {
                "max-bytes" => &mut max_bytes,
                "total-blocks" => &mut total_blocks,
                "total-bytes" => &mut total_bytes,
                _ => {
                    return Err(io::Error::other(format!(
                        "unknown DHAT counter {bench}/{key:?}"
                    )));
                }
            };
            if slot.replace(parsed).is_some() {
                return Err(io::Error::other(format!(
                    "duplicate DHAT counter {bench}/{key}"
                )));
            }
        }
        let (Some(max_bytes), Some(total_blocks), Some(total_bytes)) =
            (max_bytes, total_blocks, total_bytes)
        else {
            return Err(io::Error::other(format!(
                "DHAT benchmark {bench} missing required counters (max-bytes, total-blocks, total-bytes)"
            )));
        };
        let sample = BmfSample {
            max_bytes,
            total_blocks,
            total_bytes,
        };
        if samples.insert(bench.to_owned(), sample).is_some() {
            return Err(io::Error::other(format!(
                "duplicate DHAT benchmark {bench}"
            )));
        }
        count += 1;
    }
    Ok(count)
}

/// Write deterministic sorted Bencher Metric Format (BMF) JSON directly to `out`.
pub(super) fn write_bmf_json(
    samples: &BTreeMap<String, BmfSample>,
    out: &mut impl io::Write,
) -> io::Result<()> {
    writeln!(out, "{{")?;
    let total = samples.len();
    for (idx, (name, sample)) in samples.iter().enumerate() {
        let comma = if idx + 1 < total { "," } else { "" };
        writeln!(out, "  \"{name}\": {{")?;
        writeln!(
            out,
            "    \"max-bytes\": {{ \"value\": {} }},",
            sample.max_bytes
        )?;
        writeln!(
            out,
            "    \"total-blocks\": {{ \"value\": {} }},",
            sample.total_blocks
        )?;
        writeln!(
            out,
            "    \"total-bytes\": {{ \"value\": {} }}",
            sample.total_bytes
        )?;
        writeln!(out, "  }}{comma}")?;
    }
    writeln!(out, "}}")
}

/// Execute one isolated child process and return its validated stdout and stderr.
fn execute_child(mut command: Command, name: &str) -> io::Result<(String, Vec<u8>)> {
    let output = command
        .env("RYO_ALLOCATION_CHILD", name)
        .args(["--exact", name, "--nocapture"])
        .output()?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let receipt = format!("test {name} ... ok");
    if !output.status.success() || stdout.lines().last() != Some(receipt.as_str()) {
        return Err(io::Error::other(format!(
            "allocation case {name} did not complete ({})\n{stdout}\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    Ok((stdout, output.stderr))
}

/// Verify both process exit and the completion line emitted after the case returns.
pub(super) fn run_child(
    command: Command,
    name: &str,
    show: bool,
    out: &mut impl io::Write,
) -> io::Result<()> {
    let (stdout, stderr) = execute_child(command, name)?;
    let mut validated = BTreeMap::new();
    let _parsed = parse_bmf_samples(&stdout, name, &mut validated)?;
    if show {
        out.write_all(stdout.as_bytes())?;
        io::stderr().lock().write_all(&stderr)
    } else {
        writeln!(out, "test {name} ... ok")
    }
}

/// Run the cases declared by [`crate::allocation_cases!`] with libtest-compatible discovery
/// and direct Asymptote BMF JSON emission under `--bench`.
///
/// Nextest already launches an isolated process for each exact case. Cargo's
/// whole-suite and `--bench` invocations also isolate every case because DHAT
/// is process-wide.
///
/// # Errors
/// Reject invalid selections, missing cases, failed children, missing BMF counters, and broken output.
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
        Request::Bench(selected) => {
            let mut samples = BTreeMap::new();
            let mut failures = Vec::new();
            let executable = std::env::current_exe()?;
            for name in index.keys().filter(|name| selected.matches(name)) {
                match execute_child(Command::new(&executable), name) {
                    Ok((stdout, _stderr)) => match parse_bmf_samples(&stdout, name, &mut samples) {
                        Ok(0) => failures.push(format!(
                            "allocation case {name} emitted zero {BMF_MARKER} samples"
                        )),
                        Ok(_) => {}
                        Err(error) => failures.push(error.to_string()),
                    },
                    Err(error) => failures.push(error.to_string()),
                }
            }
            if !failures.is_empty() {
                return Err(io::Error::other(failures.join("\n")));
            }
            if samples.is_empty() {
                return Err(io::Error::other("no allocation benchmark samples emitted"));
            }
            write_bmf_json(&samples, &mut output)?;
        }
    }
    Ok(())
}
