//! Validate the paired Divan medians before reporting per-element costs.

use std::collections::BTreeMap;
use std::io;

/// Converts a finite positive Divan duration to nanoseconds.
fn nanoseconds(cell: &str) -> io::Result<f64> {
    let mut parts = cell.split_whitespace();
    let value = parts
        .next()
        .ok_or_else(|| io::Error::other("missing Divan median"))?
        .parse::<f64>()
        .map_err(io::Error::other)?;
    let scale = match parts.next() {
        Some("ps") => 0.001_f64,
        Some("ns") => 1.0_f64,
        Some("µs") => 1000.0_f64,
        Some("ms") => 1_000_000.0_f64,
        Some("s") => 1_000_000_000.0_f64,
        _ => return Err(io::Error::other("unknown Divan time unit")),
    };
    let cost = value * scale;
    if cost.is_finite() && cost > 0.0_f64 && parts.next().is_none() {
        Ok(cost)
    } else {
        Err(io::Error::other("invalid Divan median"))
    }
}

/// Parse the same finite N, 4N and relative growth values for printed and comparative reports.
fn measurements(required: &[&str], table: &str, size: u32) -> io::Result<Vec<[f64; 3]>> {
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
            current = operations.get_mut(label);
            continue;
        }
        let pair = current
            .as_deref_mut()
            .ok_or_else(|| io::Error::other("missing Divan operation"))?;
        let count = first.parse::<u32>().map_err(io::Error::other)?;
        let [small, large] = pair;
        let sample = if count == size {
            small
        } else if count == large_size {
            large
        } else {
            return Err(io::Error::other(format!("unexpected batch size {count}")));
        };
        let median = cells
            .nth(1)
            .ok_or_else(|| io::Error::other("missing Divan median"))?;
        let cost = nanoseconds(median)? / f64::from(count);
        if sample.replace(cost).is_some() {
            return Err(io::Error::other(format!(
                "duplicate Divan sample at {count}"
            )));
        }
    }
    let mut results = Vec::with_capacity(required.len());
    for &name in required {
        let Some([Some(small), Some(large)]) = operations.remove(name) else {
            return Err(io::Error::other(format!(
                "missing Divan measures for {name}"
            )));
        };
        let growth = 100.0_f64 * (large / small - 1.0_f64);
        if small <= 0.0_f64 || large <= 0.0_f64 || !growth.is_finite() {
            return Err(io::Error::other("non-finite growth"));
        }
        results.push([small, large, growth]);
    }
    Ok(results)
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
    let results = measurements(required, table, size)?;
    for (name, [small, large, growth]) in required.iter().zip(results) {
        writeln!(
            output,
            "{name} ns-per-element={small:.6} ns-per-element-4n={large:.6} growth-percent={growth:.6}"
        )?;
    }
    Ok(())
}

/// Interleave two like-for-like Divan binaries on this host, measuring the requested subjects.
///
/// # Errors
///
/// Rejects a failed process, an incomplete or malformed report, or consistently slower candidate measurements.
pub fn compare(
    required: &[&str],
    size: u32,
    mut reference: impl FnMut(u32) -> io::Result<String>,
    mut candidate: impl FnMut(u32) -> io::Result<String>,
    output: &mut impl io::Write,
) -> io::Result<()> {
    writeln!(
        output,
        "n={size} four-n={} pairs=7 divan-samples=31 statistic=median",
        u64::from(size) * 4
    )?;
    // Each pair records the slowest reference and the fastest candidate for a named measure.
    let mut bounds = vec![[(f64::NEG_INFINITY, f64::INFINITY); 3]; required.len()];
    for round in 0_u8..7 {
        let (baseline, current) = if round % 2 == 0 {
            (reference(31)?, candidate(31)?)
        } else {
            let current = candidate(31)?;
            (reference(31)?, current)
        };
        let baseline = measurements(required, &baseline, size)?;
        let current = measurements(required, &current, size)?;
        for (((name, limits), before), after) in
            required.iter().zip(&mut bounds).zip(baseline).zip(current)
        {
            for (metric, ((highest, lowest), (previous, measured))) in
                ["ns-per-element", "ns-per-element-4n", "growth-percent"]
                    .into_iter()
                    .zip(limits.iter_mut().zip(before.into_iter().zip(after)))
            {
                writeln!(
                    output,
                    "pair={} subject={name} metric={metric} reference={previous} candidate={measured}",
                    round + 1
                )?;
                *highest = highest.max(previous);
                *lowest = lowest.min(measured);
            }
        }
    }
    let mut failed = false;
    for (name, limits) in required.iter().zip(bounds) {
        let [
            _,
            (reference_4n, candidate_4n),
            (reference_growth, candidate_growth),
        ] = limits;
        if candidate_growth > reference_growth && candidate_4n <= reference_4n {
            writeln!(
                output,
                "inconclusive {name} growth-percent: higher ratio without a consistently slower 4N cost"
            )?;
        }
        for (metric, (maximum, minimum)) in ["ns-per-element", "ns-per-element-4n"]
            .into_iter()
            .zip(limits)
        {
            if minimum > maximum {
                failed = true;
                writeln!(
                    output,
                    "regression {name} {metric}: fastest candidate {minimum:.6} > slowest reference {maximum:.6}"
                )?;
            }
        }
        if candidate_growth > reference_growth && candidate_4n > reference_4n {
            writeln!(
                output,
                "regression {name} growth-percent: fastest candidate {candidate_growth:.6} > slowest reference {reference_growth:.6}; 4N cost also increased"
            )?;
        }
    }
    if failed {
        return Err(io::Error::other("growth comparison failed"));
    }
    writeln!(
        output,
        "No consistently worse metric. Overlapping samples are inconclusive for small regressions."
    )
}
