//! Register engine replays across the four-corpus matrix and Divan growth workloads.
use crate::suites::answers::AnswersReplay;
use crate::suites::completeness::CompletenessReplay;
use crate::suites::cross_file::{CrossFileReplay, cross_file_workers};
use crate::suites::demand::DemandReplay;
use crate::suites::file_lend::FileLendReplay;
use crate::suites::file_visit::FileVisitReplay;
use crate::suites::rule_budget::RuleBudgetReplay;
use crate::suites::shard_spread::SpreadReplay;
use dispatch::{
    AdmitEvaluation, BindAtoms, BindClauses, CaptureCatalog, CompactWitness, CompilePattern,
    CompileRoots, EvaluateFold, FactWords, FileRelationsSnapshot, FillCatalog, FinalizeProofs,
    FrameProgram, GroupEntries, JoinHandovers, JoinRequests, LastReaders, LocateCandidates,
    LocateFold, NumberFiles, OpenProjectTables, PackCarried, ProjectFiles, ProjectTable,
    PublishFrontier, RecoveredGuards, RegisterCrossings, ResetFacts, RuleCoverage, ScanCheck,
    ScanEvaluation, ScanMatch, ScanMiss, ScanPublish, ScreenContents, ScreenMatch, ScreenMiss,
    ScreenOrder, ScreenPlan, ScreenRecovery, UpfrontIndex,
};
use divan::{Bencher, Divan};
use population::FileTablesReplay;
use ryo_replay::Capture;
use ryo_replay::{ReplayError, Suite};
use std::io;
use std::io::{BufRead, Error, ErrorKind, Result as IoResult, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};
use suites::anchor_match::AnchorMatchReplay;
use suites::direct_walk::DirectWalkReplay;
use suites::pack_compile::PackCompileReplay;
use suites::scan::ScanReplay;
use suites::screen::ScreenReplay;
use suites::shared_flow::{ReachabilityReplay, SharedFlowReplay};
use suites::{cross_file, scan, screen};

/// Shared `RYOENG01` corpus decoder and synthetic file builder.
#[path = "performance/corpus/bench.rs"]
mod corpus;
/// Independently selectable production calls.
#[path = "performance/dispatch/bench.rs"]
mod dispatch;
/// Self-contained local fake `Tables` / `StoreFactory` double with column pooling.
#[path = "../tests/support/tables/fake.rs"]
mod fake_store;
#[path = "../tests/support/graph/factory.rs"]
mod graph;
#[path = "../tests/support/prepare/factory.rs"]
mod prepare;
#[path = "../tests/support/scan_worker/factory.rs"]
mod scan_worker;
#[path = "../tests/support/worker/factory.rs"]
mod worker;

/// Measured file-local project tables and screening witnesses.
#[path = "performance/population/bench.rs"]
mod population;
/// Production program builders for the 3-rule benchmark suite.
#[path = "performance/programs/bench.rs"]
mod programs;
/// Screening service environment and language vocabulary wiring.
#[path = "performance/screening/bench.rs"]
mod screening;
/// Replay cases and Divan growth workloads for `screen`, `scan`, and `cross_file`.
mod suites;
/// Corpus walk adapter, empty host double, and pooled `token-link` filler.
#[path = "performance/walk/bench.rs"]
mod walk;

/// Worker services selected before each recording.
#[path = "performance/workers/bench.rs"]
mod workers;

/// The measurement operations present in a complete growth run.
const OPERATIONS: [&str; 3] = [
    "screen/contents_and_checks",
    "scan/visit_and_publish",
    "cross_file/receive_and_evaluate",
];
/// Base size for synthetic growth arms (`SIZE` and `4 * SIZE`).
const SIZE: u32 = 64_u32;
/// Number of low address bytes covered by the stock-worker stack-placement control.
const STACK_WINDOW: usize = 4096_usize;

/// A live stack marker on a 16-byte boundary whose size shifts the recursive frame stride.
#[repr(align(16))]
struct StackPad<const BYTES: usize>([u8; BYTES]);

/// Replay all three engine services across the standard four-corpus matrix.
fn replay() -> Result<(), ReplayError> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/engine");
    let mut suite = Suite::from_env(io::stdout())?;
    let structural_case = Capture::manifest(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/structural/projection"),
    );
    suite.run::<PackCompileReplay<false>>(&structural_case)?;
    suite.run::<PackCompileReplay<true>>(&structural_case)?;
    suite.run::<AnchorMatchReplay<false>>(&structural_case)?;
    suite.run::<AnchorMatchReplay<true>>(&structural_case)?;
    suite.run::<DirectWalkReplay<false>>(&structural_case)?;
    suite.run::<DirectWalkReplay<true>>(&structural_case)?;
    suite.run::<SharedFlowReplay<false, false>>(&structural_case)?;
    suite.run::<ReachabilityReplay>(&structural_case)?;
    let comments = Capture::manifest(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/structural/comments"),
    );
    suite.run::<SharedFlowReplay<true, false>>(&comments)?;
    suite.run::<SharedFlowReplay<true, true>>(&comments)?;
    replay_services(&mut suite, &dir)?;
    suite.run_corpus_matrix_with::<ScreenPlan, _>(&dir, ScreenPlan::bind)?;
    suite.run_corpus_matrix_with::<BindAtoms, _>(&dir, BindAtoms::bind)?;
    suite.run_corpus_matrix_with::<BindClauses, _>(&dir, BindClauses::bind)?;
    suite.run_corpus_matrix_with::<CompactWitness, _>(&dir, CompactWitness::bind)?;
    suite.run_corpus_matrix_with::<CompilePattern, _>(&dir, CompilePattern::bind)?;
    suite.run_corpus_matrix_with::<RecoveredGuards, _>(&dir, RecoveredGuards::bind)?;
    suite.run_corpus_matrix_with::<FactWords, _>(&dir, FactWords::bind)?;
    suite.run_corpus_matrix_with::<ScreenOrder, _>(&dir, ScreenOrder::bind)?;
    suite.run_corpus_matrix_with::<CaptureCatalog, _>(&dir, CaptureCatalog::bind)?;
    suite.run_corpus_matrix_with::<UpfrontIndex, _>(&dir, UpfrontIndex::bind)?;
    suite.run_corpus_matrix_with::<RegisterCrossings, _>(&dir, RegisterCrossings::bind)?;
    suite.run_corpus_matrix_with::<GroupEntries, _>(&dir, GroupEntries::bind)?;
    suite.run_corpus_matrix_with::<ResetFacts, _>(&dir, ResetFacts::bind)?;
    suite.run_corpus_matrix_with::<DemandReplay, _>(&dir, |kit| DemandReplay::bind(&kit))?;
    suite.run_corpus_matrix_with::<PublishFrontier, _>(&dir, PublishFrontier::bind)?;
    suite.run_corpus_matrix_with::<RuleCoverage, _>(&dir, RuleCoverage::bind)?;
    suite.run_corpus_matrix_with::<FillCatalog, _>(&dir, FillCatalog::bind)?;
    suite.run_corpus_matrix_with::<FileRelationsSnapshot, _>(&dir, FileRelationsSnapshot::bind)?;
    suite.run_corpus_matrix_with::<FileLendReplay, _>(&dir, |kit| FileLendReplay::bind(&kit))?;
    suite.run_corpus_matrix_with::<JoinRequests, _>(&dir, JoinRequests::bind)?;
    suite.run_corpus_matrix_with::<JoinHandovers, _>(&dir, JoinHandovers::bind)?;
    suite.run_corpus_matrix_with::<ProjectFiles, _>(&dir, ProjectFiles::bind)?;
    suite.run_corpus_matrix_with::<LastReaders, _>(&dir, LastReaders::bind)?;
    suite.run_corpus_matrix_with::<FileTablesReplay, _>(&dir, |kit| population::bind(&kit))?;
    suite.run_corpus_matrix_with::<PackCarried, _>(&dir, |kit| PackCarried::bind(&kit))?;
    suite.run_corpus_matrix_with::<OpenProjectTables, _>(&dir, OpenProjectTables::bind)?;
    suite.run_corpus_matrix_with::<SpreadReplay, _>(&dir, |kit| SpreadReplay::bind(&kit))?;
    suite
        .run_corpus_matrix_with::<RuleBudgetReplay, _>(&dir, |kit| RuleBudgetReplay::bind(&kit))?;
    suite.run_corpus_matrix_with::<NumberFiles, _>(&dir, NumberFiles::bind)?;
    suite.run_corpus_matrix_with::<LocateCandidates, _>(&dir, LocateCandidates::bind)?;
    suite.run_corpus_matrix_with::<AdmitEvaluation, _>(&dir, AdmitEvaluation::bind)?;
    suite.run_corpus_matrix_with::<ProjectTable, _>(&dir, ProjectTable::bind)?;
    suite.run_corpus_matrix_with::<FrameProgram, _>(&dir, FrameProgram::bind)?;
    suite.run_corpus_matrix_with::<ScreenContents, _>(&dir, ScreenContents::bind)?;
    suite.run_corpus_matrix_with::<ScreenMatch, _>(&dir, ScreenMatch::bind)?;
    suite.run_corpus_matrix_with::<ScreenMiss, _>(&dir, ScreenMiss::bind)?;
    suite.run_corpus_matrix_with::<ScreenRecovery, _>(&dir, ScreenRecovery::bind)?;
    suite.run_corpus_matrix_with::<ScanMatch, _>(&dir, ScanMatch::bind)?;
    suite.run_corpus_matrix_with::<ScanMiss, _>(&dir, ScanMiss::bind)?;
    suite.run_corpus_matrix_with::<FileVisitReplay, _>(&dir, |kit| FileVisitReplay::bind(&kit))?;
    suite.run_corpus_matrix_with::<ScanCheck, _>(&dir, ScanCheck::bind)?;
    suite.run_corpus_matrix_with::<ScanEvaluation, _>(&dir, ScanEvaluation::bind)?;
    suite.run_corpus_matrix_with::<ScanPublish, _>(&dir, ScanPublish::bind)?;
    suite.run_corpus_matrix_with::<AnswersReplay, _>(&dir, |kit| AnswersReplay::bind(&kit))?;
    suite.run_corpus_matrix_with::<CompileRoots, _>(&dir, CompileRoots::bind)?;
    suite.run_corpus_matrix_with::<FinalizeProofs, _>(&dir, FinalizeProofs::bind)?;
    suite.run_corpus_matrix_with::<EvaluateFold, _>(&dir, EvaluateFold::bind)?;
    suite.run_corpus_matrix_with::<LocateFold, _>(&dir, LocateFold::bind)?;
    suite.finish()
}

/// Exercise complete services before their independently selected dispatches.
fn replay_services(suite: &mut Suite, dir: &Path) -> Result<(), ReplayError> {
    suite.run_corpus_matrix_with::<CompletenessReplay, _>(dir, |kit| {
        CompletenessReplay::bind(&kit)
    })?;
    suite.run_corpus_matrix_with::<ScreenReplay, _>(dir, |kit| {
        screening::bind_screen(workers::bind(kit))
    })?;
    suite
        .run_corpus_matrix_with::<ScanReplay, _>(dir, |kit| scan::bind_scan(workers::bind(kit)))?;
    suite.run_corpus_matrix_with::<CrossFileReplay, _>(dir, cross_file_workers)
}

/// Time `ScreenService` contents and witness checks over corpus-shaped files.
#[divan::bench(name = "screen/contents_and_checks", args = [SIZE, 4 * SIZE])]
fn bench_screen_contents_and_checks(bencher: Bencher<'_, '_>, count: u32) {
    screen::contents_and_checks(bencher, count);
}

/// Time `ScanService` per-file visits, screening, rule evaluation, and answer publishing.
#[divan::bench(name = "scan/visit_and_publish", args = [SIZE, 4 * SIZE])]
fn bench_scan_visit_and_publish(bencher: Bencher<'_, '_>, count: u32) {
    scan::visit_and_publish(bencher, count);
}

/// Time worker scans, handover receipt, project joins, and repeat memo evaluation.
#[divan::bench(name = "cross_file/receive_and_evaluate", args = [SIZE, 4 * SIZE])]
fn bench_cross_file_receive_and_evaluate(bencher: Bencher<'_, '_>, count: u32) {
    cross_file::receive_and_evaluate(bencher, count);
}

/// Captures the standard Divan report without wrapping a second clock around measured work.
fn divan_report(program: &Path, samples: u32) -> IoResult<String> {
    let child = Command::new(program)
        .arg("--divan-samples")
        .arg(samples.to_string())
        .stderr(Stdio::inherit())
        .output()?;
    if !child.status.success() {
        return Err(Error::other(format!(
            "{} failed: {}",
            program.display(),
            child.status
        )));
    }
    String::from_utf8(child.stdout).map_err(Error::other)
}

/// Print both the Divan table and its per-element scaling costs.
fn measure(samples: u32) -> IoResult<()> {
    let table = divan_report(&std::env::current_exe()?, samples)?;
    let mut output = io::stdout().lock();
    output.write_all(table.as_bytes())?;
    ryo_replay::report::write(&OPERATIONS, &table, SIZE, &mut output)
}

/// Keep each recursive frame alive until the stock registration returns.
#[inline(never)]
fn positioned<const BYTES: usize>(depth: u8, action: &mut impl FnMut()) {
    let pad = std::hint::black_box(StackPad([0_u8; BYTES]));
    if depth == 0 {
        std::hint::black_box(action)();
    } else {
        positioned::<BYTES>(depth - 1, action);
    }
    let _kept = std::hint::black_box(&pad);
}

/// Observe the live marker in the frame calling native Divan, in both probe and run modes.
#[inline(never)]
fn invoke_divan(divan: &Divan, target: Option<usize>) -> IoResult<usize> {
    let marker = StackPad([0_u8; 16]);
    let addr = std::ptr::from_ref(std::hint::black_box(&marker.0)).addr() % STACK_WINDOW;
    if let Some(expected) = target {
        if addr != expected {
            return Err(Error::other(
                "native caller missed calibrated stack position",
            ));
        }
        divan.run_benches();
    }
    let _kept = std::hint::black_box(&marker);
    Ok(addr)
}

/// Probe and run through identical stack and clock call paths.
#[inline(never)]
fn run_at<const BYTES: usize>(
    depth: u8,
    target: Option<usize>,
    divan: &Divan,
) -> IoResult<(usize, u128)> {
    let mut res = Err(Error::other("native stack callback missing"));
    positioned::<BYTES>(depth, &mut || {
        let timed = ryo_replay::sample(|| invoke_divan(divan, target));
        res = timed
            .output
            .map(|addr| (addr, timed.elapsed.wall.as_nanos()));
    });
    res
}

/// Reach the target aligned stack residue and attest the invocation.
fn reach_position<const BYTES: usize>(target: usize, divan: &Divan) -> IoResult<bool> {
    let (initial, next) = (
        run_at::<BYTES>(0, None, divan)?.0,
        run_at::<BYTES>(1, None, divan)?.0,
    );
    let stride = (next + STACK_WINDOW - initial) % STACK_WINDOW;
    if stride % 32 != 16 {
        return Ok(false);
    }
    let Some(depth) = (0_u8..=u8::MAX)
        .find(|step| (initial + usize::from(*step) * stride) % STACK_WINDOW == target)
    else {
        return Ok(false);
    };
    let (observed, wall) = run_at::<BYTES>(depth, Some(target), divan)?;
    writeln!(io::stdout(), "GROWTH_FINISHED\t{wall}\t{observed}\t{BYTES}")?;
    io::stdout().flush()?;
    Ok(true)
}

/// Execute the stock-worker schedule protocol over `input`.
fn run_stock_worker(input: impl BufRead) -> IoResult<()> {
    let large = SIZE
        .checked_mul(4)
        .ok_or_else(|| Error::other("invalid sizes"))?;
    let root = env!("CARGO_CRATE_NAME");
    writeln!(
        io::stderr(),
        "GROWTH_READY\t{SIZE}\t{}",
        OPERATIONS.join("\t")
    )?;
    for line in input.lines() {
        let line = line?;
        if line == "end" {
            return Ok(());
        }
        let mut fields = line.split('\t');
        let name = fields
            .next()
            .filter(|cand| OPERATIONS.contains(cand))
            .ok_or_else(|| Error::other("unknown stock registration"))?;
        let mut next_u32 = || {
            fields
                .next()
                .ok_or_else(|| Error::other("missing arg"))?
                .parse::<u32>()
                .map_err(Error::other)
        };
        let (requested, batch, samples) = (next_u32()?, next_u32()?, next_u32()?);
        let pos = usize::try_from(next_u32()?).map_err(Error::other)?;
        if ![SIZE, large].contains(&requested)
            || batch == 0
            || samples == 0
            || batch.checked_mul(samples).is_none()
            || pos >= STACK_WINDOW
            || !pos.is_multiple_of(16)
            || fields.next().is_some()
        {
            return Err(Error::other(
                "invalid stock workload dimensions or position",
            ));
        }
        let mut divan = Divan::default().sample_count(samples).sample_size(batch);
        for other in OPERATIONS {
            for other_size in [SIZE, large] {
                if (other, other_size) != (name, requested) {
                    divan = divan.skip_exact(format!("{root}::{other}::{other_size}"));
                }
            }
        }
        writeln!(
            io::stdout(),
            "GROWTH_NATIVE\t{name}\t{requested}\t{batch}\t{samples}\t{pos}"
        )?;
        if !reach_position::<17>(pos, &divan)? && !reach_position::<33>(pos, &divan)? {
            return Err(Error::other("unsupported native stack frame alignment"));
        }
    }
    Err(Error::new(
        ErrorKind::UnexpectedEof,
        "stock schedule missing end marker",
    ))
}

/// Run the four-corpus replay matrix and Divan growth report by default.
fn main() -> IoResult<()> {
    let args: Vec<_> = ryo_replay::bench_args(std::env::args().skip(1)).collect();
    match args.as_slice() {
        [flag, count] if flag == "--divan-samples" => Divan::default()
            .sample_count(count.parse::<u32>().map_err(Error::other)?)
            .run_benches(),
        [flag] if flag == "--stock-worker" => run_stock_worker(io::stdin().lock())?,
        [flag, reference] if flag == "--compare-growth" => {
            let (program, reference) = (
                std::env::current_exe()?.canonicalize()?,
                Path::new(reference).canonicalize()?,
            );
            if reference == program {
                return Err(Error::other("choose a separate reference bench"));
            }
            let mut output = io::stdout().lock();
            writeln!(
                output,
                "package={} reference={} candidate={}",
                env!("CARGO_PKG_NAME"),
                reference.display(),
                program.display()
            )?;
            ryo_replay::report::compare_with_two_percent_scaling(
                &OPERATIONS,
                SIZE,
                |samples| divan_report(&reference, samples),
                |samples| divan_report(&program, samples),
                &mut output,
            )?;
        }
        [flag, ..] if flag == "--compare-growth" || flag.starts_with("--compare-growth=") => {
            return Err(Error::other(
                "--compare-growth needs one reference bench path",
            ));
        }
        [flag, count] if flag == "--sample-count" => {
            measure(count.parse::<u32>().map_err(Error::other)?)?;
        }
        [] => replay().map_err(Error::other).and(measure(3))?,
        _ if ryo_replay::selected_from_args(&args) => {
            replay().map_err(Error::other)?;
        }
        _ => divan::main(),
    }
    Ok(())
}

/// Structural execution dependencies.
#[path = "../tests/support/structural/factory.rs"]
mod structural;

/// Deterministic tree fixtures for `direct_walk`.
#[path = "../tests/support/direct_walk/factory.rs"]
mod direct_walk_fixture;
