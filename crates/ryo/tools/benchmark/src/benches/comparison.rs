//! Preserve the frozen native input batches and compare both sizes at the same stack position.
use super::process::{Window, content, number, observe, stock_table};
use crate::report::reference::ScalingPolicy;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};

/// Create a private receipt directory for one qualification.
///
/// # Errors
/// Returns filesystem and random device errors.
pub fn receipt_directory() -> io::Result<PathBuf> {
    super::process::receipt_directory()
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

/// Establish one serial repetition count per operation before qualification, common to both arms and sizes.
fn calibrate(
    programs: [&Path; 2],
    directory: &Path,
    plan: &mut [[Window<'_>; 2]],
    matched: usize,
    offset: usize,
) -> io::Result<()> {
    let windows: Vec<_> = plan.iter().flatten().copied().collect();
    let [reference, candidate] = programs;
    let control = observe(
        reference,
        directory,
        "reference-pilot",
        windows
            .get(..2 * matched)
            .ok_or_else(|| io::Error::other("incomplete reference pilot"))?,
        offset,
    )?;
    let trial = observe(candidate, directory, "candidate-pilot", &windows, offset)?;
    let mut expected_arm_ns = 0_u64;
    let mut control = control.as_chunks::<2>().0.iter();
    for (pair, right) in plan.iter_mut().zip(trial.as_chunks::<2>().0) {
        let left = control.next().into_iter().flatten();
        let mut timed = f64::INFINITY;
        let mut wall = 0_u64;
        for (arm, window) in left.zip(pair.iter()).chain(right.iter().zip(pair.iter())) {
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
    qualify_package(
        ScalingPolicy::Limit(2),
        names,
        &[],
        small,
        [reference, candidate],
        directory,
    )
}

/// Compare both sizes and growth against the frozen arm and report the measured scaling.
///
/// # Errors
/// Refuses incomplete observations, failed workers, and confirmed reference regressions.
pub fn compare_reference(
    names: &[&str],
    small: u32,
    reference: &Path,
    candidate: &Path,
    directory: &Path,
) -> io::Result<()> {
    qualify_package(
        ScalingPolicy::Unregistered,
        names,
        &[],
        small,
        [reference, candidate],
        directory,
    )
}

/// Compare operations shared with the historical binary and report the measured scaling for all operations.
/// The new operations have no historical timing or reference verdict.
///
/// # Errors
/// Rejects duplicate registrations, incomplete data, and confirmed reference regressions.
pub fn compare_with_new_operations(
    comparable: &[&str],
    new: &[&str],
    small: u32,
    reference: &Path,
    candidate: &Path,
    directory: &Path,
) -> io::Result<()> {
    qualify_package(
        ScalingPolicy::Unregistered,
        comparable,
        new,
        small,
        [reference, candidate],
        directory,
    )
}

/// Use the frozen native batch sizes for shared operations and candidate sizes for new operations.
fn qualify_package(
    policy: ScalingPolicy,
    comparable: &[&str],
    new: &[&str],
    small: u32,
    [reference, candidate]: [&Path; 2],
    directory: &Path,
) -> io::Result<()> {
    let reference = reference.canonicalize()?;
    let candidate = candidate.canonicalize()?;
    if comparable.is_empty() || reference == candidate {
        return Err(io::Error::other(
            "expected signed operations and two distinct source binaries",
        ));
    }
    let names = [comparable, new].concat();
    if names
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>()
        .len()
        != names.len()
    {
        return Err(io::Error::other("duplicate signed operation"));
    }
    let frozen = stock_table(&reference, directory, "reference-stock")?;
    let mut plan = inventory(comparable, small, &frozen)?;
    if !new.is_empty() {
        let current = stock_table(&candidate, directory, "candidate-stock")?;
        plan.extend(
            inventory(&names, small, &current)?
                .into_iter()
                .filter(|[row, _]| new.contains(&row.name)),
        );
    }
    let mut offsets = [0_u8; 14];
    File::open("/dev/urandom")?.read_exact(&mut offsets)?;
    calibrate(
        [&reference, &candidate],
        directory,
        &mut plan,
        comparable.len(),
        usize::from(offsets[0]) * 16,
    )?;
    let run = |program, tag, rows| {
        let mut pair = 0_usize;
        move |_: u32| {
            let offset = offsets
                .get(pair)
                .ok_or_else(|| io::Error::other("too many qualification pairs"))?;
            let result = arm(
                program,
                directory,
                &format!("{tag}-{}", pair + 1),
                rows,
                pair,
                usize::from(*offset) * 16,
            );
            pair += 1;
            result
        }
    };
    crate::report::qualify(
        policy,
        [comparable, &names],
        small,
        run(
            &reference,
            "reference",
            plan.get(..comparable.len())
                .ok_or_else(|| io::Error::other("missing reference operations"))?,
        ),
        run(&candidate, "candidate", &plan),
        &mut io::stdout(),
    )
}

#[cfg(test)]
mod tests;
