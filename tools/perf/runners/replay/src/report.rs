//! Validate the paired Divan medians before reporting per-element costs.
pub(crate) mod checks;
pub(crate) mod reference;
use reference::ScalingPolicy;

use std::collections::BTreeMap;
use std::io;

/// Parse the same finite N, 4N and relative growth values for printed and comparative reports.
fn measurements(
    required: &[&str],
    table: &str,
    size: u32,
    sample_count: Option<u32>,
    margin_percent: u8,
) -> io::Result<Vec<([f64; 3], bool)>> {
    let large_size = size
        .checked_mul(4)
        .filter(|_| size != 0)
        .ok_or_else(|| io::Error::other("invalid growth batch size"))?;
    if required.is_empty() {
        return Err(io::Error::other("missing required subjects"));
    }
    let mut operations = BTreeMap::new();
    let mut current = None;
    for line in table.lines().filter(|line| !line.trim().is_empty()) {
        let row = line.trim_start_matches([' ', '│', '╰', '├', '─']);
        let mut cells = row.split('│');
        let label = cells.next().unwrap_or_default().trim();
        let first = label.split_whitespace().next().unwrap_or_default();
        if first == "performance" {
            continue;
        }
        if required.contains(&label) {
            if operations.insert(label, [None; 2]).is_some() {
                return Err(io::Error::other(format!(
                    "duplicate Divan operation {label}"
                )));
            }
            current = operations.get_mut(label).map(|measures| (label, measures));
            continue;
        }
        let (name, pair) = current
            .as_mut()
            .ok_or_else(|| io::Error::other("missing Divan operation"))?;
        let count = first.parse::<u32>().map_err(|error| {
            io::Error::other(format!(
                "unexpected Divan row {label} after {name}: {error}"
            ))
        })?;
        let [small, large] = pair;
        let sample = if count == size {
            small
        } else if count == large_size {
            large
        } else {
            return Err(io::Error::other(format!(
                "{name}: unexpected batch size {count}"
            )));
        };
        let median = cells
            .nth(1)
            .ok_or_else(|| io::Error::other(format!("{name} at {count}: missing Divan median")))?;
        if let Some(expected) = sample_count {
            let samples = cells
                .nth(1)
                .ok_or_else(|| {
                    io::Error::other(format!("{name} at {count}: missing Divan sample count"))
                })?
                .trim()
                .parse::<u32>()
                .map_err(|error| {
                    io::Error::other(format!(
                        "{name} at {count}: invalid Divan sample count: {error}"
                    ))
                })?;
            if samples != expected {
                return Err(io::Error::other(format!(
                    "{name} at {count}: expected {expected} Divan samples, saw {samples}"
                )));
            }
        }
        let cost = checks::nanoseconds(median)
            .map_err(|error| io::Error::other(format!("{name} at {count}: {error}")))?
            / f64::from(count);
        if sample.replace((cost, median)).is_some() {
            return Err(io::Error::other(format!(
                "duplicate Divan sample for {name} at {count}"
            )));
        }
    }
    let mut results = Vec::with_capacity(required.len());
    for &name in required {
        let Some([Some((small, short_duration)), Some((large, long_duration))]) =
            operations.remove(name)
        else {
            return Err(io::Error::other(format!(
                "missing Divan measures for {name}: need sizes {size} and {large_size}"
            )));
        };
        let growth = 100.0_f64 * (large / small - 1.0_f64);
        if small <= 0.0_f64 || large <= 0.0_f64 || !growth.is_finite() {
            return Err(io::Error::other(format!("{name}: non-finite growth")));
        }
        let within = if margin_percent == 2 {
            checks::within_two_percent(short_duration, long_duration)
                .map_err(|error| io::Error::other(format!("{name}: {error}")))?
        } else {
            growth <= 0.0_f64
        };
        results.push(([small, large, growth], within));
    }
    Ok(results)
}

/// Report fixed-column protocol errors without turning partial measurements into successes.
fn protocol<T>(
    result: io::Result<T>,
    stage: impl std::fmt::Display,
    output: &mut impl io::Write,
) -> io::Result<T> {
    match result {
        Ok(value) => Ok(value),
        Err(error) => {
            checks::write_check(
                output,
                false,
                "performance",
                "measurement-protocol",
                &format!("{stage}: {error}; no verdicts issued for the incomplete run"),
            )?;
            Err(error)
        }
    }
}

/// Writes one result for each operation after validating both sizes for every operation.
///
/// # Errors
///
/// Reports missing, malformed or duplicate observations and output write errors.
pub fn write(
    required: &[&str],
    table: &str,
    size: u32,
    output: &mut impl io::Write,
) -> io::Result<()> {
    let results = protocol(
        measurements(required, table, size, None, 0),
        "collection",
        output,
    )?;
    writeln!(
        output,
        "Collection only. Run --compare-growth to check the reference and absolute scaling requirements."
    )?;
    for (name, ([small, large, growth], _)) in required.iter().zip(results) {
        writeln!(
            output,
            "{name} ns-per-element={small:.6} ns-per-element-4n={large:.6} growth-percent={growth:.6}"
        )?;
        checks::write_check(
            output,
            true,
            name,
            "measurement-at-N",
            &format!("measured {small:.6} ns per element"),
        )?;
        checks::write_check(
            output,
            true,
            name,
            "measurement-at-4N",
            &format!("measured {large:.6} ns per element"),
        )?;
    }
    Ok(())
}

/// Measurements from one block of interleaved runs for one subject.
struct GrowthWindow {
    /// Slowest reference and fastest candidate for each measure.
    costs: [(f64, f64); 3],
    /// Observed range of the candidate's own 4N growth.
    growth: (f64, f64),
    /// Candidate observations within the selected per-operation scaling limit.
    within_limit: u8,
}

/// Record an independent block, reversing the starting arm on the second block.
fn window(
    [matched, required]: [&[&str]; 2],
    size: u32,
    block: u8,
    margin_percent: u8,
    reference: &mut impl FnMut(u32) -> io::Result<String>,
    candidate: &mut impl FnMut(u32) -> io::Result<String>,
    output: &mut impl io::Write,
) -> io::Result<Vec<GrowthWindow>> {
    let mut windows: Vec<_> = required
        .iter()
        .map(|_| GrowthWindow {
            costs: [(f64::NEG_INFINITY, f64::INFINITY); 3],
            growth: (f64::INFINITY, f64::NEG_INFINITY),
            within_limit: 0,
        })
        .collect();
    for pair in 1_u8..=7 {
        let mut arm = |names: &[&str], name: &str, result: io::Result<String>, margin| {
            let samples =
                result.and_then(|table| measurements(names, &table, size, Some(31), margin));
            protocol(
                samples,
                format_args!("{name} block {block} pair {pair}"),
                output,
            )
        };
        let (baseline, measured) = if (block + pair).is_multiple_of(2) {
            (
                arm(matched, "reference", reference(31), 0)?,
                arm(required, "candidate", candidate(31), margin_percent)?,
            )
        } else {
            let measured = arm(required, "candidate", candidate(31), margin_percent)?;
            (arm(matched, "reference", reference(31), 0)?, measured)
        };
        let mut recorded = baseline.into_iter();
        for ((name, observations), (after, within)) in
            required.iter().zip(&mut windows).zip(measured)
        {
            let [_, _, growth] = after;
            observations.within_limit += u8::from(within);
            observations.growth.0 = observations.growth.0.min(growth);
            observations.growth.1 = observations.growth.1.max(growth);
            let Some((before, _)) = recorded.next() else {
                for (metric, value) in reference::MEASURES.into_iter().zip(after) {
                    writeln!(
                        output,
                        "block={block} pair={pair} subject={name} metric={metric} candidate={value}"
                    )?;
                }
                continue;
            };
            for (metric, ((highest, lowest), (previous, value))) in
                reference::MEASURES.into_iter().zip(
                    observations
                        .costs
                        .iter_mut()
                        .zip(before.into_iter().zip(after)),
                )
            {
                writeln!(
                    output,
                    "block={block} pair={pair} subject={name} metric={metric} reference={previous} candidate={value}"
                )?;
                *highest = highest.max(previous);
                *lowest = lowest.min(value);
            }
        }
    }
    Ok(windows)
}

/// Compare N and 4N against a measured reference, then check the candidate's own cost per element.
///
/// # Errors
///
/// Rejects malformed or failed arms, a confirmed reference regression, or an unqualified candidate scaling target.
pub fn compare(
    required: &[&str],
    size: u32,
    reference: impl FnMut(u32) -> io::Result<String>,
    candidate: impl FnMut(u32) -> io::Result<String>,
    output: &mut impl io::Write,
) -> io::Result<()> {
    qualify(
        ScalingPolicy::Limit(0),
        [required, required],
        size,
        reference,
        candidate,
        output,
    )
}

/// Compare to the reference unchanged and allow up to 2% inclusive N-to-4N cost growth.
///
/// # Errors
///
/// Returns an error on an incomplete run, a reference regression, or any operation
/// without fourteen qualifying scaling observations.
pub fn compare_with_two_percent_scaling(
    required: &[&str],
    size: u32,
    reference: impl FnMut(u32) -> io::Result<String>,
    candidate: impl FnMut(u32) -> io::Result<String>,
    output: &mut impl io::Write,
) -> io::Result<()> {
    qualify(
        ScalingPolicy::Limit(2),
        [required, required],
        size,
        reference,
        candidate,
        output,
    )
}

/// Apply the package scaling policy independently of all reference comparisons.
pub(crate) fn qualify(
    policy: ScalingPolicy,
    [matched, required]: [&[&str]; 2],
    size: u32,
    mut reference: impl FnMut(u32) -> io::Result<String>,
    mut candidate: impl FnMut(u32) -> io::Result<String>,
    output: &mut impl io::Write,
) -> io::Result<()> {
    writeln!(
        output,
        "n={size} four-n={} blocks=2 pairs=7 divan-samples=31 statistic=median",
        u64::from(size) * 4
    )?;
    let margin_percent = policy.write_header(output)?;
    if !required.starts_with(matched) {
        return Err(io::Error::other(
            "matched operations must precede new operations",
        ));
    }
    let mut price = |block| {
        window(
            [matched, required],
            size,
            block,
            margin_percent,
            &mut reference,
            &mut candidate,
            output,
        )
    };
    let first = price(1)?;
    let second = price(2)?;
    let mut regressions = 0_usize;
    let mut misses = 0_usize;
    let mut inconclusive = 0_usize;
    for ((name, initial), confirmation) in required.iter().zip(first).zip(second) {
        if matched.contains(name) {
            regressions += reference::performance(name, initial.costs, confirmation.costs, output)?;
        } else {
            writeln!(output, "source {name}: new operation; no frozen comparison")?;
        }
        let (low, high) = initial.growth;
        let (repeat_low, repeat_high) = confirmation.growth;
        if policy.unregistered() {
            reference::unregistered(
                output,
                name,
                initial.growth,
                confirmation.growth,
                initial.within_limit + confirmation.within_limit,
            )?;
            continue;
        }
        let (status, verdict, reason) =
            reference::absolute_status(initial.within_limit, confirmation.within_limit);
        misses += usize::from(status == "miss");
        inconclusive += usize::from(status == "inconclusive");
        writeln!(
            output,
            "target {name} cost-per-element-N-to-4N={status} growth-percent=[{low:.6},{high:.6}] confirmation=[{repeat_low:.6},{repeat_high:.6}]"
        )?;
        checks::write_check(
            output,
            verdict,
            name,
            "absolute-scaling",
            &format!(
                "{reason}; limit={margin_percent}% inclusive, observations-within={}/14; growth-percent=[{low:.6},{high:.6}] confirmation=[{repeat_low:.6},{repeat_high:.6}]",
                initial.within_limit + confirmation.within_limit
            ),
        )?;
    }
    if policy.unregistered() {
        return reference::comparison_result(output, regressions);
    }
    writeln!(
        output,
        "qualification reference-regressions={regressions} target-misses={misses} target-inconclusive={inconclusive}"
    )?;
    if regressions != 0 || misses != 0 || inconclusive != 0 {
        return Err(io::Error::other(format!(
            "package did not qualify: {regressions} reference regressions, {misses} target misses, {inconclusive} inconclusive targets"
        )));
    }
    writeln!(
        output,
        "Package targets observed at the two measured sizes. Overlap with the reference is inconclusive for small regressions."
    )
}
