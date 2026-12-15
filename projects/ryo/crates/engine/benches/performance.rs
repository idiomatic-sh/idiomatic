//! Register engine replays across the four-corpus matrix and Divan growth workloads.

/// Shared `RYOENG01` corpus decoder and synthetic file builder.
#[path = "performance/corpus/bench.rs"]
mod corpus;
/// Independently selectable production calls.
#[path = "performance/dispatch/bench.rs"]
mod dispatch;
/// Self-contained local fake `Tables` / `StoreFactory` double with column pooling.
#[path = "../tests/support/tables/fake.rs"]
mod fake_store;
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

use divan::Bencher;
use ryo_replay::{ReplayError, Suite};
use std::io::{self, Write as _};
use std::process::{Command, Stdio};
use suites::{cross_file, scan, screen};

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

/// Services selected before the recording clock starts.
#[derive(Clone)]
pub(crate) struct Workers<I, D, O, T, A> {
    /// Recorder shared with the engine worker.
    kit: I,
    /// Record literal preparation and per-file dictionary operations on this worker.
    dictionaries: D,
    /// Infrastructure outside the selected component's measurement scope.
    unmeasured: O,
    /// Reusable file readers and syntax lookups.
    pub(crate) trees: T,
    /// Table services sharing the worker's recorder.
    pub(crate) table: A,
}

/// Bind the recording worker and the independent setup dictionaries before replay.
fn workers<I>(
    kit: I,
) -> Workers<
    I,
    impl ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
    impl ryo_symbols::intern::interface::InternServicePort<Instruments = instrumentation::Off>,
    impl ryo_tree::trees::interface::TreesServicePort,
    impl ryo_table::table::interface::TableServicePort + 'static,
>
where
    I: instrumentation::Instruments,
{
    use ryo_table::table::interface::TableServicePort as _;
    let table = ryo_table::factory::new(
        kit.clone(),
        ryo_table::row_lookup::types::IndexSpare::default(),
    );
    Workers {
        trees: ryo_tree::factory::new(kit.clone(), table.clone().row_lookup()),
        table,
        dictionaries: ryo_symbols::factory::new(kit.clone()),
        unmeasured: ryo_symbols::factory::new(instrumentation::Off),
        kit,
    }
}

/// Replay all three engine services across the standard four-corpus matrix.
fn replay() -> Result<(), ReplayError> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/engine");
    let mut suite = Suite::from_env(io::stdout())?;
    suite.run_corpus_matrix_with::<screen::ScreenReplay, _>(&dir, workers)?;
    suite.run_corpus_matrix_with::<scan::ScanReplay, _>(&dir, workers)?;
    suite.run_corpus_matrix_with::<cross_file::CrossFileReplay, _>(&dir, workers)?;
    suite.run_corpus_matrix_with::<dispatch::ScreenPlan, _>(&dir, dispatch::ScreenPlan::bind)?;
    suite.run_corpus_matrix_with::<dispatch::BindClauses, _>(&dir, dispatch::BindClauses::bind)?;
    suite.run_corpus_matrix_with::<dispatch::CompactWitness, _>(
        &dir,
        dispatch::CompactWitness::bind,
    )?;
    suite.run_corpus_matrix_with::<dispatch::CompilePattern, _>(
        &dir,
        dispatch::CompilePattern::bind,
    )?;
    suite.run_corpus_matrix_with::<dispatch::RecoveredGuards, _>(
        &dir,
        dispatch::RecoveredGuards::bind,
    )?;
    suite.run_corpus_matrix_with::<dispatch::FactWords, _>(&dir, dispatch::FactWords::bind)?;
    suite.run_corpus_matrix_with::<dispatch::ScreenOrder, _>(&dir, dispatch::ScreenOrder::bind)?;
    suite.run_corpus_matrix_with::<dispatch::CaptureCatalog, _>(
        &dir,
        dispatch::CaptureCatalog::bind,
    )?;
    suite
        .run_corpus_matrix_with::<dispatch::UpfrontIndex, _>(&dir, dispatch::UpfrontIndex::bind)?;
    suite.run_corpus_matrix_with::<dispatch::RegisterCrossings, _>(
        &dir,
        dispatch::RegisterCrossings::bind,
    )?;
    suite
        .run_corpus_matrix_with::<dispatch::GroupEntries, _>(&dir, dispatch::GroupEntries::bind)?;
    suite.run_corpus_matrix_with::<dispatch::ResetFacts, _>(&dir, dispatch::ResetFacts::bind)?;
    suite.run_corpus_matrix_with::<dispatch::ResolveDemand, _>(
        &dir,
        dispatch::ResolveDemand::bind,
    )?;
    suite.run_corpus_matrix_with::<dispatch::PublishFrontier, _>(
        &dir,
        dispatch::PublishFrontier::bind,
    )?;
    suite
        .run_corpus_matrix_with::<dispatch::RuleCoverage, _>(&dir, dispatch::RuleCoverage::bind)?;
    suite.run_corpus_matrix_with::<dispatch::FillCatalog, _>(&dir, dispatch::FillCatalog::bind)?;
    suite.run_corpus_matrix_with::<dispatch::OpenWorker, _>(&dir, dispatch::OpenWorker::bind)?;
    suite
        .run_corpus_matrix_with::<dispatch::JoinRequests, _>(&dir, dispatch::JoinRequests::bind)?;
    suite.run_corpus_matrix_with::<dispatch::JoinHandovers, _>(
        &dir,
        dispatch::JoinHandovers::bind,
    )?;
    suite
        .run_corpus_matrix_with::<dispatch::ProjectFiles, _>(&dir, dispatch::ProjectFiles::bind)?;
    suite.run_corpus_matrix_with::<dispatch::LastReaders, _>(&dir, dispatch::LastReaders::bind)?;
    suite.run_corpus_matrix_with::<dispatch::SpreadJobs, _>(&dir, dispatch::SpreadJobs::bind)?;
    suite.run_corpus_matrix_with::<dispatch::BudgetCheck, _>(&dir, dispatch::BudgetCheck::bind)?;
    suite.run_corpus_matrix_with::<dispatch::NumberFiles, _>(&dir, dispatch::NumberFiles::bind)?;
    suite.run_corpus_matrix_with::<dispatch::LocateCandidates, _>(
        &dir,
        dispatch::LocateCandidates::bind,
    )?;
    suite.run_corpus_matrix_with::<dispatch::AdmitEvaluation, _>(
        &dir,
        dispatch::AdmitEvaluation::bind,
    )?;
    suite
        .run_corpus_matrix_with::<dispatch::ProjectTable, _>(&dir, dispatch::ProjectTable::bind)?;
    suite
        .run_corpus_matrix_with::<dispatch::FrameProgram, _>(&dir, dispatch::FrameProgram::bind)?;
    suite.run_corpus_matrix_with::<dispatch::ScreenContents, _>(
        &dir,
        dispatch::ScreenContents::bind,
    )?;
    suite.run_corpus_matrix_with::<dispatch::ScreenMatch, _>(&dir, dispatch::ScreenMatch::bind)?;
    suite.run_corpus_matrix_with::<dispatch::ScreenMiss, _>(&dir, dispatch::ScreenMiss::bind)?;
    suite.run_corpus_matrix_with::<dispatch::ScreenRecovery, _>(
        &dir,
        dispatch::ScreenRecovery::bind,
    )?;
    suite.run_corpus_matrix_with::<dispatch::ScanMatch, _>(&dir, dispatch::ScanMatch::bind)?;
    suite.run_corpus_matrix_with::<dispatch::ScanMiss, _>(&dir, dispatch::ScanMiss::bind)?;
    suite.run_corpus_matrix_with::<dispatch::ScanRead, _>(&dir, dispatch::ScanRead::bind)?;
    suite.run_corpus_matrix_with::<dispatch::ScanCheck, _>(&dir, dispatch::ScanCheck::bind)?;
    suite.run_corpus_matrix_with::<dispatch::ScanEvaluation, _>(
        &dir,
        dispatch::ScanEvaluation::bind,
    )?;
    suite.run_corpus_matrix_with::<dispatch::ScanPublish, _>(&dir, dispatch::ScanPublish::bind)?;
    suite
        .run_corpus_matrix_with::<dispatch::CompileRoots, _>(&dir, dispatch::CompileRoots::bind)?;
    suite.run_corpus_matrix_with::<dispatch::FinalizeProofs, _>(
        &dir,
        dispatch::FinalizeProofs::bind,
    )?;
    suite
        .run_corpus_matrix_with::<dispatch::EvaluateFold, _>(&dir, dispatch::EvaluateFold::bind)?;
    suite.run_corpus_matrix_with::<dispatch::LocateFold, _>(&dir, dispatch::LocateFold::bind)?;
    suite.finish()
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
fn divan_report(program: &std::path::Path, samples: u32) -> io::Result<String> {
    let child = Command::new(program)
        .arg("--divan-samples")
        .arg(samples.to_string())
        .stderr(Stdio::inherit())
        .output()?;
    if !child.status.success() {
        return Err(io::Error::other(format!(
            "{} failed: {}",
            program.display(),
            child.status
        )));
    }
    String::from_utf8(child.stdout).map_err(io::Error::other)
}

/// Print both the Divan table and its per-element scaling costs.
fn measure(samples: u32) -> io::Result<()> {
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
fn invoke_divan(divan: &divan::Divan, target: Option<usize>) -> io::Result<usize> {
    let marker = StackPad([0_u8; 16]);
    let addr = std::ptr::from_ref(std::hint::black_box(&marker.0)).addr() % STACK_WINDOW;
    if let Some(expected) = target {
        if addr != expected {
            return Err(io::Error::other(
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
    divan: &divan::Divan,
) -> io::Result<(usize, u128)> {
    let mut res = Err(io::Error::other("native stack callback missing"));
    positioned::<BYTES>(depth, &mut || {
        let timed = ryo_replay::sample(|| invoke_divan(divan, target));
        res = timed
            .output
            .map(|addr| (addr, timed.elapsed.wall.as_nanos()));
    });
    res
}

/// Reach the target aligned stack residue and attest the invocation.
fn reach_position<const BYTES: usize>(target: usize, divan: &divan::Divan) -> io::Result<bool> {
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
fn run_stock_worker(input: impl io::BufRead) -> io::Result<()> {
    let large = SIZE
        .checked_mul(4)
        .ok_or_else(|| io::Error::other("invalid sizes"))?;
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
            .ok_or_else(|| io::Error::other("unknown stock registration"))?;
        let mut next_u32 = || {
            fields
                .next()
                .ok_or_else(|| io::Error::other("missing arg"))?
                .parse::<u32>()
                .map_err(io::Error::other)
        };
        let (requested, batch, samples) = (next_u32()?, next_u32()?, next_u32()?);
        let pos = usize::try_from(next_u32()?).map_err(io::Error::other)?;
        if ![SIZE, large].contains(&requested)
            || batch == 0
            || samples == 0
            || batch.checked_mul(samples).is_none()
            || pos >= STACK_WINDOW
            || !pos.is_multiple_of(16)
            || fields.next().is_some()
        {
            return Err(io::Error::other(
                "invalid stock workload dimensions or position",
            ));
        }
        let mut divan = divan::Divan::default()
            .sample_count(samples)
            .sample_size(batch);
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
            return Err(io::Error::other("unsupported native stack frame alignment"));
        }
    }
    Err(io::Error::new(
        io::ErrorKind::UnexpectedEof,
        "stock schedule missing end marker",
    ))
}

/// Run the four-corpus replay matrix and Divan growth report by default.
fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args()
        .skip(1)
        .filter(|arg| arg != "--bench")
        .collect();
    match args.as_slice() {
        [flag, count] if flag == "--divan-samples" => divan::Divan::default()
            .sample_count(count.parse::<u32>().map_err(io::Error::other)?)
            .run_benches(),
        [flag] if flag == "--stock-worker" => run_stock_worker(io::stdin().lock())?,
        [flag, reference] if flag == "--compare-growth" => {
            let (program, reference) = (
                std::env::current_exe()?.canonicalize()?,
                std::path::Path::new(reference).canonicalize()?,
            );
            if reference == program {
                return Err(io::Error::other("choose a separate reference bench"));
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
            return Err(io::Error::other(
                "--compare-growth needs one reference bench path",
            ));
        }
        [flag, count] if flag == "--sample-count" => {
            measure(count.parse::<u32>().map_err(io::Error::other)?)?;
        }
        [] => replay().map_err(io::Error::other).and(measure(3))?,
        _ if ryo_replay::selected_from_args(&args) => {
            replay().map_err(io::Error::other)?;
        }
        _ => divan::main(),
    }
    Ok(())
}
