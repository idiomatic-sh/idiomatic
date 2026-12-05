//! Validate the paired Divan medians before reporting per-element costs.

use std::collections::BTreeMap;
use std::io;

/// The measurement operations present in a complete run.
const OPERATIONS: [&str; 3] = ["bare_probe", "off_outcome", "off_probe"];

/// Converts a finite positive Divan duration to nanoseconds.
fn nanoseconds(cell: &str) -> io::Result<f64> {
    let mut parts = cell.split_whitespace();
    let value = parts.next().and_then(|number| number.parse::<f64>().ok());
    let scale = match parts.next() {
        Some("ps") => 0.001_f64,
        Some("ns") => 1.0_f64,
        Some("µs") => 1000.0_f64,
        Some("ms") => 1_000_000.0_f64,
        Some("s") => 1_000_000_000.0_f64,
        _ => return Err(io::Error::other("unknown Divan time unit")),
    };
    value
        .map(|number| number * scale)
        .filter(|cost| cost.is_finite() && *cost > 0.0_f64 && parts.next().is_none())
        .ok_or_else(|| io::Error::other("invalid Divan median"))
}

/// Writes one result for each operation after validating all six measured rows.
pub(crate) fn write(table: &str, size: u32, output: &mut impl io::Write) -> io::Result<()> {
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
        if OPERATIONS.contains(&label) {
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
    for name in OPERATIONS {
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
