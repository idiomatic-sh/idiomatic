//! The standalone gate is the profiling composition root. Reports never enter a
//! provider or the engine and remain separate from the normal stdout protocol.
use super::{Cli, PackHitInstruments, PassMeta, PassSummary, QueryRequest, run_once};
use cpu_time::ProcessTime;
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use ryo_profiler::timing::{NativeClock, TimedRecorder, WorkerReport};
use serde::Serialize;
use std::io::Write;
use std::path::Path;
use std::time::Instant;

#[derive(Clone)]
struct ProfileKit<K> {
    recorder: K,
    leaves: bool,
    packs: PackHitInstruments,
}

impl<K: Instruments> Instruments for ProfileKit<K> {
    type Start = K::Start;

    fn enter(&self, point: PointName) -> Self::Start {
        self.recorder.enter(point)
    }

    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        self.recorder.leave(start, counts);
    }

    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        self.recorder.outcome(point, outcome);
        self.packs.outcome(point, outcome);
    }

    fn measure_leaf<T>(&self, point: PointName, operation: impl FnOnce() -> T) -> T {
        if self.leaves {
            self.measure(point, operation)
        } else {
            operation()
        }
    }
}

#[derive(Serialize)]
struct Report<'a> {
    pass: &'a str,
    requested_workers: usize,
    leaves: bool,
    wall_ns: u128,
    process_cpu_ns: u128,
    process_peak_rss_bytes: Option<u64>,
    sha256_all: &'a str,
    sha256_dedup: &'a str,
    workers: Vec<WorkerReport>,
}

/// Linux process high-water mark, including any earlier pass in this process.
fn peak_rss() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let bytes = status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))?;
    bytes
        .trim()
        .strip_suffix(" kB")?
        .trim()
        .parse::<u64>()
        .ok()?
        .checked_mul(1024)
}

/// Publish only completed observations. Never overwrite an earlier pass.
fn publish(directory: &Path, pass: &str, report: &impl Serialize) -> Result<(), String> {
    let path = directory.join(format!("{pass}.timing.json"));
    let bytes = serde_json::to_vec_pretty(report).map_err(|error| error.to_string())?;
    std::fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    let mut file = std::fs::File::create_new(&path)
        .map_err(|error| format!("create {}: {error}", path.display()))?;
    file.write_all(&bytes)
        .and_then(|()| file.write_all(b"\n"))
        .map_err(|error| format!("write {}: {error}", path.display()))
}

pub(super) fn execute(
    directory: &Path,
    cli: &Cli,
    meta: &PassMeta<'_>,
    py_target: &str,
    requests: Vec<QueryRequest>,
) -> Result<PassSummary, String> {
    let kit = ProfileKit {
        recorder: TimedRecorder::new(NativeClock::default()),
        leaves: cli.profile_leaves,
        packs: PackHitInstruments::default(),
    };
    let wall = Instant::now();
    let cpu = ProcessTime::now();
    let mut summary = run_once(
        meta,
        py_target,
        cli.workers,
        cli.cache_dir.as_deref(),
        requests,
        kit.clone(),
    )?;
    let process_cpu_ns = cpu.elapsed().as_nanos();
    let wall_ns = wall.elapsed().as_nanos();
    let process_peak_rss_bytes = peak_rss();
    let workers = kit.recorder.snapshot()?;
    if workers.is_empty() {
        return Err("no workers reported a profiling point".into());
    }
    if cli.incremental_edit_one_file {
        let (hits, misses) = kit.packs.counts();
        summary.ryopack_hits = Some(hits);
        summary.ryopack_misses = Some(misses);
    }
    let report = Report {
        pass: meta.pass_name,
        requested_workers: cli.workers,
        leaves: cli.profile_leaves,
        wall_ns,
        process_cpu_ns,
        process_peak_rss_bytes,
        sha256_all: &summary.sha256_all,
        sha256_dedup: &summary.sha256_dedup,
        workers,
    };
    publish(directory, meta.pass_name, &report)?;
    Ok(summary)
}
