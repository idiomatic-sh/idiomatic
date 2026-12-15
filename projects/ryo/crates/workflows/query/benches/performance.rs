//! Replay multi-corpus query execution and measure Divan growth and provider variants.

#![expect(
    clippy::inline_modules,
    clippy::expect_used,
    reason = "hex-replays and variants-benched place bench modules under benches/{inbound,application,domain,outbound,performance}"
)]
use application::budget::{BudgetCheckReplay, BudgetReadErrorReplay, BudgetReplay};
use application::pipeline::{PipelineReplay, ScopeReplay, bind_pipeline, bind_scope};
use application::spread::SpreadReplay;
use divan::Bencher;
use domain::admit::AdmitReplay;
use domain::answer_codec::AnswerCodecReplay;
use domain::decode::DecodeReplay;
use domain::route::RouteReplay;
use inbound::use_cases::query::{BASE_INPUTS, QueryReplay, bind_query};
use inbound::use_cases::rows::{RowsReplay, bind_rows};
use inbound::use_cases::{query as UseCasesquery, rows as UseCasesrows};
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
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError, Suite,
};
use std::io;
use std::io::{Error, Result as IoResult, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};

/// Strict selection of the query fixture and its callers.
#[path = "../tests/support/query/fixtures.rs"]
mod query_fixture;

/// Inputs shared with the load adapter tests.
#[path = "../tests/support/load/fixtures.rs"]
pub(crate) mod load_queries;

/// Shared loader construction and captured session counters.
mod fixtures;

/// Shared observations for the disk and memory corpus adapters.
#[path = "../tests/support/corpus/fixtures.rs"]
pub(crate) mod corpus_walk;

/// Caller-side structured tracing recorder shared with the session-report unit tests.
#[path = "../tests/support/session_report/fixtures.rs"]
pub(crate) mod report_events;

/// Shared fake `Tables` / `StoreFactory` double for replay benches.
#[path = "../tests/support/tables/fake.rs"]
pub(crate) mod fake_store;

#[path = "inbound"]
mod inbound {
    //! Inbound use-case replay modules.
    pub(crate) mod use_cases {
        //! Colocated use-case replay modules.
        pub(crate) mod query;
        pub(crate) mod rows;
    }
}

#[path = "application"]
mod application {
    //! Application service replay modules.
    pub(crate) mod budget;
    pub(crate) mod pipeline;
    pub(crate) mod spread;
}

#[path = "domain"]
mod domain {
    //! Domain service replay modules.
    pub(crate) mod admit;
    pub(crate) mod answer_codec;
    pub(crate) mod decode;
    pub(crate) mod route;
}

#[path = "outbound"]
mod outbound {
    //! Outbound port adapter replay modules.
    pub(crate) mod cache {
        //! Cache adapter replays.
        pub(crate) mod discard;
        pub(crate) mod file;
        pub(crate) mod memory;
    }
    pub(crate) mod corpus {
        //! Corpus adapter replays.
        pub(crate) mod ignore;
        pub(crate) mod memory;
    }
    pub(crate) mod load;
    pub(crate) mod memory;
    pub(crate) mod path_globs;
    pub(crate) mod query_headings;
    pub(crate) mod refusal;
    pub(crate) mod scheduler {
        //! Scheduler adapter replays.
        pub(crate) mod rayon_over;
        pub(crate) mod sequential;
    }
    pub(crate) mod session_report {
        //! Session report adapter replays.
        pub(crate) mod check_session_line;
        pub(crate) mod node_counters_event;
        pub(crate) mod off;
    }
}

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

/// Lend the recorder to one nested owner, then verify the full captured report.
macro_rules! domain_replay {
    ($case:ident, $batch:ident, $op:literal) => {
        #[doc = concat!("One production call of ", $op, ".")]
        struct $case;
        impl<Bind> ReplayCase<RecordingKit, (RecordingKit, Bind)> for $case
        where
            $batch: ReplayCase<RecordingKit, (ComponentKit, Bind), Expected = Vec<String>>,
        {
            const OPERATION: OperationId = OperationId::new($op);
            type Prepared = <$batch as ReplayCase<RecordingKit, (ComponentKit, Bind)>>::Prepared;
            type Expected = Vec<String>;
            type Output<'a>
                = <$batch as ReplayCase<RecordingKit, (ComponentKit, Bind)>>::Output<'a>
            where
                Self::Prepared: 'a;

            fn prepare(
                capture: &Capture,
                (kit, bind): (RecordingKit, Bind),
            ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
                $batch::prepare(capture, (kit.at_point($op), bind))
            }
            fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
                <$batch as ReplayCase<RecordingKit, (ComponentKit, Bind)>>::run(state)
            }
            fn verify<'a>(
                expected: &Self::Expected,
                actual: Self::Output<'a>,
                checks: &mut OracleChecks,
            ) where
                Self::Prepared: 'a,
            {
                <$batch as ReplayCase<RecordingKit, (ComponentKit, Bind)>>::verify(
                    expected, actual, checks,
                );
            }
        }
    };
}
domain_replay!(
    AdmissionGroupsReplay,
    PipelineReplay,
    "query.partition_compatible_groups"
);
domain_replay!(OverlayMergerReplay, PipelineReplay, "query.merge_overlays");
domain_replay!(
    ShardPlannerReplay,
    PipelineReplay,
    "query.build_routed_shards_with_keeping"
);
domain_replay!(
    SlotDecoderReplay,
    PipelineReplay,
    "query.decode_slot_answers"
);
domain_replay!(RowsRequestReplay, RowsReplay, "query.rows.request");
domain_replay!(RowsReportReplay, RowsReplay, "query.rows.report");
domain_replay!(RowProjectorReplay, RowsReplay, "query.project_rows");

/// Public operations measured in Divan growth benchmarks.
const SUBJECTS: &[&str] = &["query", "rows"];

/// Measure `QueryUseCase::query` at `BASE_INPUTS` and `4 * BASE_INPUTS`.
#[divan::bench(args = [BASE_INPUTS, 4_u16 * BASE_INPUTS])]
fn query(bencher: Bencher<'_, '_>, size: u16) {
    let measured = UseCasesquery::query_growth(bencher, size);
    assert!(measured.is_ok(), "could not measure query at {size} inputs");
}

/// Measure `RowsUseCase::rows` at `BASE_INPUTS` and `4 * BASE_INPUTS`.
#[divan::bench(args = [BASE_INPUTS, 4_u16 * BASE_INPUTS])]
fn rows(bencher: Bencher<'_, '_>, size: u16) {
    let measured = UseCasesrows::rows_growth(bencher, size);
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
    suite.run_corpus_matrix::<BudgetReplay<RecordingKit>>(&dir)?;
    suite.run_corpus_matrix::<BudgetCheckReplay<false>>(&dir)?;
    suite.run_corpus_matrix::<BudgetCheckReplay<true>>(&dir)?;
    suite.run::<BudgetReadErrorReplay>(Capture::manifest(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/budget/read_error"),
    ))?;
    suite.run_corpus_matrix_with::<AdmissionGroupsReplay, _>(&dir, pipeline_component)?;
    suite.run_corpus_matrix_with::<OverlayMergerReplay, _>(&dir, pipeline_component)?;
    suite.run_corpus_matrix_with::<ShardPlannerReplay, _>(&dir, pipeline_component)?;
    suite.run_corpus_matrix_with::<SlotDecoderReplay, _>(&dir, pipeline_component)?;
    suite.run_corpus_matrix_with::<RowProjectorReplay, _>(&dir, rows_component)?;
    suite.run_corpus_matrix_with::<ScopeReplay<true>, _>(&dir, |kit| {
        (kit, bind_scope::<ComponentKit>)
    })?;
    suite.run_corpus_matrix_with::<ScopeReplay<false>, _>(&dir, |kit| {
        (kit, bind_scope::<ComponentKit>)
    })?;
    suite.run_corpus_matrix_with::<PipelineReplay, _>(&dir, |kit| {
        (kit, bind_pipeline::<RecordingKit>)
    })?;
    suite.run_corpus_matrix::<SpreadReplay<RecordingKit>>(&dir)?;
    suite.run_corpus_matrix::<AdmitReplay<RecordingKit>>(&dir)?;
    suite.run_corpus_matrix::<AnswerCodecReplay<RecordingKit>>(&dir)?;
    suite.run_corpus_matrix::<DecodeReplay<RecordingKit>>(&dir)?;
    suite.run_corpus_matrix::<RouteReplay<RecordingKit>>(&dir)?;
    suite.run_corpus_matrix::<LoadReplay<RecordingKit>>(&dir)?;
    outbound::load::run_persisted(&mut suite)?;
    suite.run_corpus_matrix::<MemoryReplay<RecordingKit>>(&dir)?;
    suite.run_corpus_matrix::<ExactBudgetReplay<false>>(&dir)?;
    suite.run_corpus_matrix::<ExactBudgetReplay<true>>(&dir)?;
    suite.run_corpus_matrix::<PathGlobsReplay<RecordingKit>>(&dir)?;
    suite.run_corpus_matrix::<QueryHeadingsReplay<RecordingKit>>(&dir)?;
    suite.run_corpus_matrix::<RefusalReplay<RecordingKit>>(&dir)?;
    suite.run_corpus_matrix::<DiscardReplay<RecordingKit>>(&dir)?;
    suite.run_corpus_matrix::<FileReplay<RecordingKit>>(&dir)?;
    suite.run_corpus_matrix::<MemoryCacheReplay<RecordingKit>>(&dir)?;
    suite.run_corpus_matrix::<IgnoreReplay<RecordingKit>>(&dir)?;
    suite.run_corpus_matrix::<MemoryCorpusReplay<RecordingKit>>(&dir)?;
    suite.run_corpus_matrix::<RayonOverReplay<RecordingKit>>(&dir)?;
    suite.run_corpus_matrix::<SequentialReplay<RecordingKit>>(&dir)?;
    suite.run_corpus_matrix::<CheckSessionLineReplay<RecordingKit>>(&dir)?;
    suite.run_corpus_matrix::<NodeCountersEventReplay<RecordingKit>>(&dir)?;
    suite.run_corpus_matrix::<OffReplay<RecordingKit>>(&dir)?;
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

fn main() -> IoResult<()> {
    let args: Vec<String> = std::env::args()
        .skip(1)
        .filter(|arg| arg != "--bench")
        .collect();
    match args.as_slice() {
        [flag, count] if flag == "--divan-samples" => {
            ryo_replay::benches::worker::paired_benches()
                .sample_count(count.parse::<u32>().map_err(Error::other)?)
                .run_benches();
        }
        [flag] if flag == "--stock-worker" => {
            ryo_replay::benches::worker::run(
                SUBJECTS,
                u32::from(BASE_INPUTS),
                env!("CARGO_CRATE_NAME"),
                io::stdin().lock(),
            )?;
        }
        [flag, count] if flag == "--growth" || flag == "--sample-count" => {
            growth(count.parse::<u32>().map_err(Error::other)?)?;
        }
        [] => {
            let cases = replay().map_err(Error::other);
            let measurements = growth(3_u32);
            cases.and(measurements)?;
        }
        _ => replay().map_err(Error::other)?,
    }
    Ok(())
}
