//! Benchmarks for a bare operation and the default adapter.

use ryo_measure::{Instruments as _, InstrumentsOff, OutcomeName, PointName};
use std::hint::black_box;
use std::time::Instant;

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

/// Median nanoseconds per element from three independent observations.
fn per_element(step: Step, count: u32) -> f64 {
    let mut samples = [0.0_f64; 3].map(|_| {
        let start = Instant::now();
        batch(black_box(step), count);
        start.elapsed().as_secs_f64() * 1e9_f64 / f64::from(count)
    });
    samples.sort_by(f64::total_cmp);
    let [_, median, _] = samples;
    median
}

/// Prints the three measures for each operation.
fn report() -> std::io::Result<()> {
    use std::io::Write as _;
    let stdout = std::io::stdout();
    let mut output = stdout.lock();
    let operations: [(&str, Step); 3] = [
        ("bare_probe", bare_step),
        ("off_probe", off_step),
        ("off_outcome", outcome_step),
    ];
    for (name, step) in operations {
        let small = per_element(step, SIZE);
        let large = per_element(step, 4 * SIZE);
        let growth = 100.0_f64 * (large / small - 1.0_f64);
        writeln!(
            output,
            "{name} ns-per-element={small:.6} ns-per-element-4n={large:.6} growth-percent={growth:.6}"
        )?;
    }
    Ok(())
}

/// Runs only the fixed-work entry for Callgrind, otherwise runs the timing suite.
fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() == Some("--ir-probe") {
        let step: Step = match args.next().as_deref() {
            Some("bare_probe") => bare_step,
            Some("off_probe") => off_step,
            _ => return Err(std::io::Error::other("expected bare_probe or off_probe")),
        };
        probe_region(black_box(step));
    } else {
        divan::main();
        report()?;
    }
    Ok(())
}
