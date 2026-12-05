//! Benchmarks for a bare operation and the default adapter.

use ryo_measure::{Instruments as _, InstrumentsOff, OutcomeName, PointName};
use std::hint::black_box;
use std::io::{self, Write as _};
use std::process::{Command, Stdio};

/// The fixed work count used by both instruction probes.
const SIZE: u32 = 4096;
/// A bench-owned measurement point.
const POINT: PointName = PointName::literal(b"measure.probe");
/// A bench-owned outcome.
const DONE: OutcomeName = OutcomeName::literal(b"done");
/// One identical input operation, optionally observed by Off.
type Step = fn(u32) -> u32;

/// The common calculation.
fn bare_step(value: u32) -> u32 {
    value.wrapping_add(1)
}

/// The same calculation enclosed by a measurement point.
fn off_step(value: u32) -> u32 {
    let off = InstrumentsOff::new();
    let start = off.enter(POINT);
    let result = bare_step(value);
    off.leave(start, 1.into(), 1.into());
    result
}

/// The same calculation reporting an outcome.
fn outcome_step(value: u32) -> u32 {
    InstrumentsOff::new().outcome(POINT, DONE);
    bare_step(value)
}

/// Runs a matched batch and consumes each result.
fn batch(step: Step, count: u32) {
    for input in 0..count {
        let _result = black_box(step(black_box(input)));
    }
}

/// Callgrind toggles collection exactly at this boundary.
#[inline(never)]
fn probe_region(step: Step) {
    batch(step, SIZE);
}

/// Bare baseline at both batch sizes.
#[divan::bench(args = [SIZE, 4 * SIZE])]
fn bare_probe(count: u32) {
    batch(black_box(bare_step), count);
}

/// Enter and leave at both batch sizes.
#[divan::bench(args = [SIZE, 4 * SIZE])]
fn off_probe(count: u32) {
    batch(black_box(off_step), count);
}

/// Outcome at both batch sizes.
#[divan::bench(args = [SIZE, 4 * SIZE])]
fn off_outcome(count: u32) {
    batch(black_box(outcome_step), count);
}

/// Reads a duration as displayed by the pinned Divan runner.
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
        .ok_or_else(|| io::Error::other("invalid Divan time"))
}

/// Reports the per-element cost at both sizes using the medians from the same Divan run.
fn report(table: &str, output: &mut impl io::Write) -> io::Result<()> {
    let mut operation = "";
    let mut small_cost = None;
    for line in table.lines() {
        let row = line.trim_start_matches([' ', '│', '╰', '├', '─']);
        let mut cells = row.split('│');
        let entry = cells.next().unwrap_or_default().split_whitespace().next();
        match entry {
            Some(name @ ("bare_probe" | "off_probe" | "off_outcome")) => {
                operation = name;
                small_cost = None;
            }
            Some(size) if !operation.is_empty() => {
                let Ok(count) = size.parse::<u32>() else {
                    continue;
                };
                let Some(median) = cells.nth(1).filter(|value| !value.trim().is_empty()) else {
                    continue;
                };
                let cost = nanoseconds(median)? / f64::from(count);
                if count == SIZE {
                    small_cost = Some(cost);
                    continue;
                }
                if count == 4 * SIZE
                    && let Some(small) = small_cost
                {
                    let growth = 100.0_f64 * (cost / small - 1.0_f64);
                    writeln!(
                        output,
                        "{operation} ns-per-element={small:.6} ns-per-element-4n={cost:.6} growth-percent={growth:.6}"
                    )?;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Captures the standard Divan report without putting a second clock around the measured work.
fn measure(samples: u32) -> io::Result<()> {
    let child = Command::new(std::env::current_exe()?)
        .arg("--divan-samples")
        .arg(samples.to_string())
        .stderr(Stdio::inherit())
        .output()?;
    let mut output = io::stdout().lock();
    output.write_all(&child.stdout)?;
    if !child.status.success() {
        return Err(io::Error::other(child.status.to_string()));
    }
    let table = str::from_utf8(&child.stdout).map_err(io::Error::other)?;
    report(table, &mut output)
}

/// Runs only the fixed-work entry for Callgrind, otherwise runs the timing suite.
fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args()
        .skip(1)
        .filter(|arg| arg != "--bench")
        .collect();
    match args.as_slice() {
        [flag, mode] if flag == "--ir-probe" => {
            let step: Step = match mode.as_str() {
                "bare_probe" => bare_step,
                "off_probe" => off_step,
                _ => return Err(io::Error::other("expected bare_probe or off_probe")),
            };
            probe_region(black_box(step));
        }
        [flag, count] if flag == "--divan-samples" => {
            let samples = count.parse::<u32>().map_err(io::Error::other)?;
            divan::Divan::default().sample_count(samples).run_benches();
        }
        [flag, count] if flag == "--sample-count" => {
            measure(count.parse::<u32>().map_err(io::Error::other)?)?;
        }
        [] => measure(3)?,
        _ => divan::main(),
    }
    Ok(())
}
