//! Launch and bound native worker processes and retain their raw output.
use crate::report::checks::nanoseconds;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Store the complete output even when a worker fails or exceeds its resource limit.
pub(super) fn invoke(
    program: &Path,
    args: &[&str],
    directory: &Path,
    tag: &str,
    input: Stdio,
) -> io::Result<String> {
    let raw = directory.join(format!("{tag}.raw"));
    let errors = directory.join(format!("{tag}.stderr"));
    let status = Command::new("timeout")
        .args(["--kill-after=5s", "300s", "prlimit", "--as=536870912", "--"])
        .arg(program)
        .args(args)
        .stdin(input)
        .stdout(File::create_new(&raw)?)
        .stderr(File::create_new(&errors)?)
        .status()?;
    if !status.success() {
        return Err(io::Error::other(format!(
            "{} {args:?} failed ({status}); see {}",
            program.display(),
            errors.display()
        )));
    }
    fs::read_to_string(raw)
}

/// Run one native worker using the exact schedule persisted with the receipt.
pub(super) fn run_schedule(
    program: &Path,
    directory: &Path,
    tag: &str,
    schedule: &str,
) -> io::Result<String> {
    let path = directory.join(format!("{tag}.schedule"));
    fs::write(&path, schedule)?;
    invoke(
        program,
        &["--stock-worker"],
        directory,
        tag,
        File::open(path)?.into(),
    )
}

/// Capture the reference program's original adaptive sample windows before scheduling paired work.
pub(super) fn stock_table(program: &Path, directory: &Path, tag: &str) -> io::Result<String> {
    invoke(
        program,
        &["--divan-samples", "31"],
        directory,
        tag,
        Stdio::null(),
    )
}

/// Make an exclusive directory for the raw native tables and workload schedules.
///
/// # Errors
/// Returns a filesystem error if the random source or fresh directory is unavailable.
pub(super) fn receipt_directory() -> io::Result<PathBuf> {
    let mut salt = [0_u8; 8];
    File::open("/dev/urandom")?.read_exact(&mut salt)?;
    let directory =
        std::env::temp_dir().join(format!("ryo-growth-{:016x}", u64::from_le_bytes(salt)));
    fs::DirBuilder::new().create(&directory)?;
    Ok(directory)
}

/// Remove the tree structure around a terminal Divan row.
pub(super) fn content(line: &str) -> &str {
    line.trim_start_matches([' ', '│', '╰', '├', '─'])
}

/// Read a positive stock sample count or size.
pub(super) fn number(value: Option<&str>) -> io::Result<u32> {
    value
        .and_then(|field| field.trim().parse().ok())
        .filter(|n| *n > 0)
        .ok_or_else(|| io::Error::other("expected a positive Divan count"))
}

/// One native window using the original number of resident inputs.
#[derive(Clone, Copy)]
pub(super) struct Window<'name> {
    /// Registered operation name.
    pub name: &'name str,
    /// Number of elements passed to the registered function.
    pub size: u32,
    /// Simultaneously prepared instances in one original native sample.
    pub batch: u32,
    /// Serial repetitions of that batch in one reported group.
    pub repeats: u32,
}

/// Keep all original raw prices, parse the mean of each serial group, and validate its provenance.
pub(super) fn observe(
    program: &Path,
    directory: &Path,
    tag: &str,
    windows: &[Window<'_>],
    position: usize,
) -> io::Result<Vec<Observation>> {
    let mut schedule = String::new();
    for item in windows {
        writeln!(
            &mut schedule,
            "{}\t{}\t{}\t{}\t{position}",
            item.name, item.size, item.batch, item.repeats
        )
        .map_err(io::Error::other)?;
    }
    schedule.push_str("end\n");
    let raw = run_schedule(program, directory, tag, &schedule)?;
    parse(&raw, &schedule, windows)
}

/// Reject partial or misattributed observations before using original native means.
pub(super) fn parse(
    raw: &str,
    schedule: &str,
    windows: &[Window<'_>],
) -> io::Result<Vec<Observation>> {
    let mut blocks = raw.split("GROWTH_NATIVE\t");
    if !blocks.next().unwrap_or_default().trim().is_empty() {
        return Err(io::Error::other(
            "unexpected output before native inventory",
        ));
    }
    let mut values = Vec::with_capacity(windows.len());
    for (expected, window) in schedule.lines().zip(windows) {
        let mut lines = blocks
            .next()
            .unwrap_or_default()
            .lines()
            .filter(|line| !line.trim().is_empty());
        let witnessed = lines.next();
        let header = lines.next().unwrap_or_default();
        let subject = content(lines.next().unwrap_or_default())
            .split('│')
            .next()
            .unwrap_or_default()
            .trim();
        let fields: Vec<_> = content(lines.next().unwrap_or_default())
            .split('│')
            .map(str::trim)
            .collect();
        let [label, _, median, mean, samples, iters] = fields.as_slice() else {
            return Err(io::Error::other("invalid native duration row"));
        };
        if witnessed != Some(expected)
            || !header.contains("fastest")
            || subject != window.name
            || number(label.split_whitespace().next())? != window.size
            || number(Some(samples))? != window.repeats
            || Some(number(Some(iters))?) != window.batch.checked_mul(window.repeats)
        {
            return Err(io::Error::other(format!(
                "mismatched native window {expected}"
            )));
        }
        let mut completed = lines
            .next()
            .and_then(|line| line.strip_prefix("GROWTH_FINISHED\t"))
            .unwrap_or_default()
            .split('\t');
        let wall = completed
            .next()
            .and_then(|field| field.parse::<u64>().ok())
            .filter(|n| *n > 0)
            .ok_or_else(|| io::Error::other("missing completed native window"))?;
        if completed.next() != expected.rsplit('\t').next()
            || !matches!(completed.next(), Some("17" | "33"))
            || completed.next().is_some()
        {
            return Err(io::Error::other(
                "wrong immediate native caller position or invalid stack-frame receipt",
            ));
        }
        if lines.next().is_some() {
            return Err(io::Error::other("extra native duration row"));
        }
        values.push(Observation {
            median_ns: nanoseconds(median)?,
            mean_ns: nanoseconds(mean)?,
            mean: (*mean).to_owned(),
            wall,
        });
    }
    if blocks.next().is_some() {
        return Err(io::Error::other("unexpected extra native window"));
    }
    Ok(values)
}

/// Raw native prices and bounded outer setup cost for one worker invocation of Divan.
pub(super) struct Observation {
    /// Native per-iteration median used for a precision estimate in the pilot.
    pub median_ns: f64,
    /// Native mean used to order the 31 serial groups.
    pub mean_ns: f64,
    /// Source decimal retained for the exact 2% boundary.
    pub mean: String,
    /// Elapsed nanoseconds including untimed preparation for the pilot resource cap.
    pub wall: u64,
}
