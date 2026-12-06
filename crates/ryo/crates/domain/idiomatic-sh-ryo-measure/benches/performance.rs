//! Benchmarks for a bare operation and the default adapter.

/// Registered package replay suites.
mod suites {
    pub(crate) mod instruments;
}

/// Named Divan comparisons required in the completed report.
const OPERATIONS: [&str; 3] = ["bare_probe", "off_outcome", "off_probe"];

/// Run and verify the real captured Off workload before printing timings.
fn replay(options: Result<ryo_replay_core::Suite, ryo_replay_core::ReplayError>) -> io::Result<()> {
    let mut suite = options.map_err(io::Error::other)?;
    let case_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/instruments/django-index-build");
    suites::instruments::register(&mut suite, &ryo_replay_core::Capture::manifest(&case_dir))
        .map_err(io::Error::other)?;
    suite.finish().map_err(io::Error::other)
}

use ryo_measure::{Instruments as _, OutcomeName, PointName};
use std::hint::black_box;
use std::io::{self, Write as _};
use std::process::{Command, Stdio};

/// The fixed work count used by both instruction probes.
const SIZE: u32 = 4096;
/// A bench-owned measurement point.
const POINT: PointName = ryo_measure::instruments::service::point_literal(b"measure.probe");
/// A bench-owned outcome.
const DONE: OutcomeName = ryo_measure::instruments::service::outcome_literal(b"done");
/// One identical input operation, optionally observed by Off.
type Step = fn(u32) -> u32;

/// The common calculation.
fn bare_step(value: u32) -> u32 {
    value.wrapping_add(1)
}

/// The same calculation enclosed by a measurement point.
fn off_step(value: u32) -> u32 {
    let off = ryo_measure::instruments::service::off();
    let start = off.enter(POINT);
    let result = bare_step(value);
    off.leave(start, 1.into(), 1.into());
    result
}

/// The same calculation reporting an outcome.
fn outcome_step(value: u32) -> u32 {
    ryo_measure::instruments::service::off().outcome(POINT, DONE);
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
    ryo_replay_core::report::write(&OPERATIONS, table, SIZE, &mut output)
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
            replay(ryo_replay_core::Suite::from_args(
                ["--samples".into(), count.clone()],
                io::stdout(),
            ))?;
            measure(count.parse::<u32>().map_err(io::Error::other)?)?;
        }
        [] => {
            replay(ryo_replay_core::Suite::from_env(io::stdout()))?;
            measure(3)?;
        }
        [flag, ..] if matches!(flag.as_str(), "--case" | "--list" | "--samples") => {
            replay(ryo_replay_core::Suite::from_env(io::stdout()))?;
        }
        _ => divan::main(),
    }
    Ok(())
}
