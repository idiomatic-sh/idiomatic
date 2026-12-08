//! Preserve the frozen native input batches and compare both sizes at the same stack position.
use crate::report::{checks::nanoseconds, compare_with_two_percent_scaling};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Make an exclusive directory for the raw native tables and workload schedules.
///
/// # Errors
/// Returns a filesystem error if the random source or fresh directory is unavailable.
pub fn receipt_directory() -> io::Result<PathBuf> {
    let mut salt = [0_u8; 8];
    File::open("/dev/urandom")?.read_exact(&mut salt)?;
    let directory =
        std::env::temp_dir().join(format!("ryo-growth-{:016x}", u64::from_le_bytes(salt)));
    fs::DirBuilder::new().create(&directory)?;
    Ok(directory)
}

/// Store the complete output even when a worker fails or exceeds its resource limit.
fn invoke(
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

/// Remove the tree structure around a terminal Divan row.
fn content(line: &str) -> &str {
    line.trim_start_matches([' ', '│', '╰', '├', '─'])
}

/// Read a positive stock sample count or size.
fn number(value: Option<&str>) -> io::Result<u32> {
    value
        .and_then(|field| field.trim().parse().ok())
        .filter(|n| *n > 0)
        .ok_or_else(|| io::Error::other("expected a positive Divan count"))
}

/// One native window using the original number of resident inputs.
#[derive(Clone, Copy)]
struct Window<'name> {
    /// Registered operation name.
    name: &'name str,
    /// Number of elements passed to the registered function.
    size: u32,
    /// Simultaneously prepared instances in one original native sample.
    batch: u32,
    /// Serial repetitions of that batch in one reported group.
    repeats: u32,
}

/// Read and validate both native workloads for every signed operation.
fn inventory<'name>(
    names: &[&'name str],
    small: u32,
    text: &str,
) -> io::Result<Vec<[Window<'name>; 2]>> {
    let large = small
        .checked_mul(4)
        .filter(|_| small > 0)
        .ok_or_else(|| io::Error::other("invalid workload size"))?;
    let mut found = BTreeMap::new();
    let mut order = Vec::new();
    let mut active = None;
    for line in text.lines().skip(1).filter(|line| !line.trim().is_empty()) {
        let row = content(line);
        let first = row.split('│').next().unwrap_or_default().trim();
        if let Some(name) = names.iter().find(|name| **name == first) {
            if order.contains(name) {
                return Err(io::Error::other("duplicate native registration"));
            }
            order.push(*name);
            active = Some(*name);
            continue;
        }
        let size = number(first.split_whitespace().next())?;
        let name = active.ok_or_else(|| io::Error::other("missing operation name"))?;
        let mut counts = row.rsplit('│');
        let iters = number(counts.next())?;
        if number(counts.next())? != 31
            || !iters.is_multiple_of(31)
            || ![small, large].contains(&size)
            || found.insert((name, size), iters / 31).is_some()
        {
            return Err(io::Error::other(format!(
                "invalid native sample inventory for {name} at {size}"
            )));
        }
    }
    let window = |name, size| -> io::Result<Window<'_>> {
        let batch = *found
            .get(&(name, size))
            .ok_or_else(|| io::Error::other(format!("missing workload {name} at {size}")))?;
        Ok(Window {
            name,
            size,
            batch,
            repeats: 7,
        })
    };
    if order.len() != names.len() {
        return Err(io::Error::other("missing native registration"));
    }
    order
        .into_iter()
        .map(|name| Ok([window(name, small)?, window(name, large)?]))
        .collect()
}

/// Keep all original raw prices, parse the mean of each serial group, and validate its provenance.
fn observe(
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
    let path = directory.join(format!("{tag}.schedule"));
    fs::write(&path, &schedule)?;
    let raw = invoke(
        program,
        &["--stock-worker"],
        directory,
        tag,
        File::open(path)?.into(),
    )?;
    parse(&raw, &schedule, windows)
}

/// Reject partial or misattributed observations before using original native means.
fn parse(raw: &str, schedule: &str, windows: &[Window<'_>]) -> io::Result<Vec<Observation>> {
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
struct Observation {
    /// Native per-iteration median used for a precision estimate in the pilot.
    median_ns: f64,
    /// Native mean used to order the 31 serial groups.
    mean_ns: f64,
    /// Source decimal retained for the exact 2% boundary.
    mean: String,
    /// Elapsed nanoseconds including untimed preparation for the pilot resource cap.
    wall: u64,
}

/// Establish one serial repetition count per operation before qualification, common to both arms and sizes.
fn calibrate(
    programs: [&Path; 2],
    directory: &Path,
    plan: &mut [[Window<'_>; 2]],
    offset: usize,
) -> io::Result<()> {
    let windows: Vec<_> = plan.iter().flatten().copied().collect();
    let [reference, candidate] = programs;
    let control = observe(reference, directory, "reference-pilot", &windows, offset)?;
    let trial = observe(candidate, directory, "candidate-pilot", &windows, offset)?;
    let mut expected_arm_ns = 0_u64;
    for ((pair, left), right) in plan
        .iter_mut()
        .zip(control.as_chunks::<2>().0)
        .zip(trial.as_chunks::<2>().0)
    {
        let mut timed = f64::INFINITY;
        let mut wall = 0_u64;
        for (arm, window) in left
            .iter()
            .zip(pair.iter())
            .chain(right.iter().zip(pair.iter()))
        {
            timed = timed.min(arm.median_ns * f64::from(window.batch));
            wall = wall.max(arm.wall.div_ceil(7));
        }
        let mut repeats = 1_u32;
        while timed * f64::from(repeats) < 100_000.0_f64 && u64::from(repeats) <= 8_000_000 / wall {
            repeats *= 2;
        }
        expected_arm_ns = expected_arm_ns
            .saturating_add(wall.saturating_mul(u64::from(repeats)).saturating_mul(62));
        for window in pair {
            window.repeats = repeats;
        }
    }
    if expected_arm_ns > 300_000_000_000 {
        return Err(io::Error::other(
            "pilot forecasts more than the 300-second worker budget",
        ));
    }
    Ok(())
}

/// Collect a median of 31 serial-group means using alternating size order.
fn arm(
    program: &Path,
    directory: &Path,
    tag: &str,
    plan: &[[Window<'_>; 2]],
    pair: usize,
    offset: usize,
) -> io::Result<String> {
    let mut schedule = Vec::new();
    for &[small, large] in plan {
        for group in 0_usize..31 {
            schedule.extend(if (pair + group).is_multiple_of(2) {
                [small, large]
            } else {
                [large, small]
            });
        }
    }
    let observations = observe(program, directory, tag, &schedule, offset)?;
    let mut by_size = BTreeMap::new();
    for (window, value) in schedule.iter().zip(observations) {
        by_size
            .entry((window.name, window.size))
            .or_insert_with(Vec::new)
            .push(value);
    }
    let mut result = String::from("performance\n");
    for &[small, large] in plan {
        writeln!(&mut result, "{}", small.name).map_err(io::Error::other)?;
        for window in [small, large] {
            let series = by_size
                .get_mut(&(window.name, window.size))
                .ok_or_else(|| io::Error::other("missing grouped operation"))?;
            series.sort_by(|left, right| left.mean_ns.total_cmp(&right.mean_ns));
            let (Some(first), Some(median), Some(last)) =
                (series.first(), series.get(15), series.last())
            else {
                return Err(io::Error::other("incomplete median"));
            };
            let iters = u64::from(window.batch) * u64::from(window.repeats) * 31;
            writeln!(
                &mut result,
                "{} {} │ {} │ {} │ grouped │ 31 │ {iters}",
                window.size, first.mean, last.mean, median.mean
            )
            .map_err(io::Error::other)?;
        }
    }
    fs::write(directory.join(format!("{tag}.table")), &result)?;
    Ok(result)
}

/// Apply the package's signed comparison to 14 pairs at shared ASLR-enabled positions.
///
/// # Errors
/// Refuses invalid or incomplete observations, worker failures and failed performance grades.
pub fn qualify(
    names: &[&str],
    small: u32,
    reference: &Path,
    candidate: &Path,
    directory: &Path,
) -> io::Result<()> {
    if names.is_empty() || reference.canonicalize()? == candidate.canonicalize()? {
        return Err(io::Error::other(
            "expected signed operations and two distinct source binaries",
        ));
    }
    let control = invoke(
        reference,
        &["--divan-samples", "31"],
        directory,
        "reference-stock",
        Stdio::null(),
    )?;
    let mut plan = inventory(names, small, &control)?;
    let mut bytes = [0_u8; 14];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    calibrate(
        [reference, candidate],
        directory,
        &mut plan,
        usize::from(bytes[0]) * 16,
    )?;
    let plan = &plan;
    let run = |program, name: &'static str| {
        let mut pair = 0_usize;
        move |_: u32| {
            let offset = bytes
                .get(pair)
                .ok_or_else(|| io::Error::other("too many qualification pairs"))?;
            let tag = format!("{name}-{}", pair + 1);
            let result = arm(
                program,
                directory,
                &tag,
                plan,
                pair,
                usize::from(*offset) * 16,
            );
            pair += 1;
            result
        }
    };
    compare_with_two_percent_scaling(
        names,
        small,
        run(reference, "reference"),
        run(candidate, "candidate"),
        &mut io::stdout(),
    )
}

#[cfg(test)]
mod tests;
