//! Replay multi-corpus query execution and measure Divan growth and provider variants.

#![expect(
    clippy::inline_modules,
    reason = "hex-replays places bench case modules directly under benches/inbound/use_cases and benches/outbound/<port>"
)]
use application::budget::{BudgetCheckReplay, BudgetReadErrorReplay, BudgetReplay, bind_budget};
use application::pipeline::{PipelineReplay, SlotObserverReplay, bind_pipeline, bind_scope};
use application::spread::SpreadReplay;
use divan::{Bencher, Divan};
use domain::admit::AdmissionGroupsReplay;
use domain::answer_codec::ScopeReplay;
use domain::decode::{RowProjectorReplay, SlotDecoderReplay};
use domain::route::{OverlayMergerReplay, ShardPlannerReplay};
use inbound::use_cases::query as UseCasesquery;
use inbound::use_cases::query::{
    BASE_INPUTS, QueryReplay, RowsReplay, RowsReportReplay, RowsRequestReplay, bind_query,
    bind_rows,
};
use outbound::cache::discard::DiscardReplay;
use outbound::cache::file::FileReplay;
use outbound::cache::memory::MemoryCacheReplay;
use outbound::corpus::ignore::IgnoreReplay;
use outbound::corpus::memory;
use outbound::corpus::memory::MemoryCorpusReplay;
use outbound::load::LoadReplay;
use outbound::memory::{ExactBudgetReplay, MemoryReplay};
use outbound::path_globs::PathGlobsReplay;
use outbound::query_headings::QueryHeadingsReplay;
use outbound::refusal::RefusalReplay;
use outbound::scheduler::rayon_over::RayonOverReplay;
use outbound::scheduler::sequential::SequentialReplay;
use outbound::session_report::check_session_line::CheckSessionLineReplay;
use outbound::session_report::node_counters_event::NodeCountersEventReplay;
use outbound::session_report::off::OffReplay;
use ryo_replay::{Capture, ComponentKit, RecordingKit, ReplayError, Suite};
use std::error::Error as StdError;
use std::io;
use std::io::{Error, Result as IoResult, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};

#[path = "../tests/support/catalog/factory.rs"]
mod catalog;
#[path = "../tests/support/cross_file_parts/factory.rs"]
mod cross_file_parts;
#[path = "../tests/support/language/fake.rs"]
mod language;
#[path = "../tests/support/load/fixtures.rs"]
pub(crate) mod load_queries;
#[path = "../tests/support/loader/factory.rs"]
mod loader;
#[path = "../tests/support/plan/factory.rs"]
mod plan;
#[path = "../tests/support/query/fixtures.rs"]
mod query_fixture;
#[path = "../tests/support/session_report/fixtures.rs"]
pub(crate) mod report_events;
#[path = "../tests/support/snapshots/factory.rs"]
mod snapshots;
#[path = "../tests/support/tables/fake.rs"]
mod tables;
#[path = "../tests/support/visit/factory.rs"]
mod visit;

/// Shared replay harness builders and language doubles.
mod fixtures;

mod application;
mod domain;
mod inbound;
mod outbound;

/// Cache provider variant benchmark.
#[path = "performance/cache/bench.rs"]
mod cache;
/// Corpus provider variant benchmark.
#[path = "performance/corpus/bench.rs"]
mod corpus;
/// Load provider variant benchmark.
#[path = "performance/load/bench.rs"]
mod load;
/// Scheduler provider variant benchmark.
#[path = "performance/scheduler/bench.rs"]
mod scheduler;
/// Session report provider variant benchmark.
#[path = "performance/session_report/bench.rs"]
mod session_report;

/// Public operations measured in Divan growth benchmarks.
const SUBJECTS: &[&str] = &["query", "rows"];

/// Measure `QueryUseCase::query` at `BASE_INPUTS` and `4 * BASE_INPUTS`.
#[divan::bench(args = [BASE_INPUTS, 4_u16 * BASE_INPUTS])]
fn query(bencher: Bencher<'_, '_>, size: u16) {
    let measured = UseCasesquery::query_growth(bencher, size);
    assert!(measured.is_ok(), "could not measure query at {size} inputs");
}

/// Measure `QueryUseCase::rows` at `BASE_INPUTS` and `4 * BASE_INPUTS`.
#[divan::bench(args = [BASE_INPUTS, 4_u16 * BASE_INPUTS])]
fn rows(bencher: Bencher<'_, '_>, size: u16) {
    let measured = UseCasesquery::rows_growth(bencher, size);
    assert!(measured.is_ok(), "could not measure rows at {size} inputs");
}

/// Run the component replay cases across the standard four-corpus matrix.
fn replay() -> Result<(), ReplayError> {
    let dir = memory::subject_dir();
    let mut suite = Suite::from_env(io::stdout())?;
    let rows_component = |kit| (kit, bind_rows::<ComponentKit>);
    let pipeline_component = |kit| (kit, bind_pipeline::<ComponentKit>);
    suite.run_corpus_matrix_with::<QueryReplay, _>(&dir, |kit| (kit, bind_query))?;
    suite.run_corpus_matrix_with::<RowsReplay, _>(&dir, |kit| (kit, bind_rows::<RecordingKit>))?;
    suite.run_corpus_matrix_with::<RowsRequestReplay, _>(&dir, rows_component)?;
    suite.run_corpus_matrix_with::<RowsReportReplay, _>(&dir, rows_component)?;
    suite.run_corpus_matrix_with::<BudgetReplay<RecordingKit, _>, _>(&dir, |kit| {
        (kit, bind_budget::<RecordingKit>)
    })?;
    suite.run_corpus_matrix_with::<BudgetCheckReplay<_, false>, _>(&dir, |kit| {
        (kit, bind_budget::<RecordingKit>)
    })?;
    suite.run_corpus_matrix_with::<BudgetCheckReplay<_, true>, _>(&dir, |kit| {
        (kit, bind_budget::<RecordingKit>)
    })?;
    suite.run_with::<BudgetReadErrorReplay<_>, _>(
        &Capture::manifest(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/budget/read_error"),
        ),
        |kit| (kit, bind_budget::<RecordingKit>),
    )?;
    suite.run_corpus_matrix_with::<AdmissionGroupsReplay, _>(&dir, pipeline_component)?;
    suite.run_corpus_matrix_with::<OverlayMergerReplay, _>(&dir, pipeline_component)?;
    suite.run_corpus_matrix_with::<ShardPlannerReplay, _>(&dir, pipeline_component)?;
    suite.run_corpus_matrix_with::<SlotDecoderReplay, _>(&dir, pipeline_component)?;
    suite.run_corpus_matrix_with::<SlotObserverReplay, _>(&dir, pipeline_component)?;
    suite.run_corpus_matrix_with::<RowProjectorReplay, _>(&dir, rows_component)?;
    suite.run_corpus_matrix_with::<ScopeReplay<true>, _>(&dir, |kit| {
        (kit, bind_scope::<ComponentKit>)
    })?;
    suite.run_corpus_matrix_with::<ScopeReplay<false>, _>(&dir, |kit| {
        (kit, bind_scope::<ComponentKit>)
    })?;
    suite.run_corpus_matrix_with::<PipelineReplay, _>(&dir, |kit| {
        (kit.at_point("query.query"), bind_pipeline::<ComponentKit>)
    })?;
    suite.run_corpus_matrix::<SpreadReplay>(&dir)?;
    suite.run_corpus_matrix::<LoadReplay>(&dir)?;
    outbound::load::run_persisted(&mut suite)?;
    suite.run_corpus_matrix::<MemoryReplay>(&dir)?;
    suite.run_corpus_matrix::<ExactBudgetReplay<false>>(&dir)?;
    suite.run_corpus_matrix::<ExactBudgetReplay<true>>(&dir)?;
    suite.run_corpus_matrix::<PathGlobsReplay>(&dir)?;
    suite.run_corpus_matrix::<QueryHeadingsReplay>(&dir)?;
    suite.run_corpus_matrix::<RefusalReplay>(&dir)?;
    suite.run_corpus_matrix::<DiscardReplay>(&dir)?;
    suite.run_corpus_matrix::<FileReplay>(&dir)?;
    suite.run_corpus_matrix::<MemoryCacheReplay>(&dir)?;
    suite.run_corpus_matrix::<IgnoreReplay>(&dir)?;
    suite.run_corpus_matrix::<MemoryCorpusReplay>(&dir)?;
    suite.run_corpus_matrix::<RayonOverReplay>(&dir)?;
    suite.run_corpus_matrix::<SequentialReplay>(&dir)?;
    suite.run_corpus_matrix::<CheckSessionLineReplay>(&dir)?;
    suite.run_corpus_matrix::<NodeCountersEventReplay>(&dir)?;
    suite.run_corpus_matrix::<OffReplay>(&dir)?;
    suite.finish()
}

/// Run the Divan growth kernel in a child process and return its formatted table.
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

/// Print both the Divan table and its normalized per-input growth report.
fn growth(samples: u32) -> IoResult<()> {
    let table = divan_report(&std::env::current_exe()?, samples)?;
    let mut output = io::stdout().lock();
    output.write_all(table.as_bytes())?;
    ryo_replay::report::write(SUBJECTS, &table, u32::from(BASE_INPUTS), &mut output)?;
    drop(output);
    ryo_replay::benches::worker::variant_benches()
        .sample_count(samples)
        .run_benches();
    Ok(())
}

/// Dispatch between replay checks, Divan growth kernels, and variant benchmarks.
fn main() -> Result<(), Box<dyn StdError>> {
    let args: Vec<String> = std::env::args().collect();
    if let Some(position) = args.iter().position(|arg| arg == "--divan-samples") {
        let samples: u32 = args
            .get(position + 1_usize)
            .ok_or("missing sample count after --divan-samples")?
            .parse()?;
        Divan::default().sample_count(samples).run_benches();
        return Ok(());
    }
    if args.iter().any(|arg| arg == "--growth") {
        let samples = args
            .iter()
            .position(|arg| arg == "--samples")
            .and_then(|pos| args.get(pos + 1_usize))
            .map_or(Ok(10_u32), |value| value.parse())?;
        growth(samples)?;
        return Ok(());
    }
    replay()?;
    Ok(())
}
