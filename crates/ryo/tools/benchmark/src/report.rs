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
        } else if count == 4 * size {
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
    let mut summary = Vec::new();
    for &name in required {
        let Some([Some(small), Some(large)]) = operations.get(name) else {
            return Err(io::Error::other(format!(
                "missing Divan measures for {name}"
            )));
        };
        let growth = 100.0_f64 * (large / small - 1.0_f64);
        if !growth.is_finite() {
            return Err(io::Error::other("non-finite growth"));
        }
        io::Write::write_fmt(
            &mut summary,
            format_args!(
                "{name} ns-per-element={small:.6} ns-per-element-4n={large:.6} growth-percent={growth:.6}\n"
            ),
        )?;
    }
    output.write_all(&summary)
}
