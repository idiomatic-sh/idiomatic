//! Benchmark inputs shared by the load and reporting replays.
use crate::outbound::corpus::memory::InnerOff;
use instrumentation::Instruments;
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_operators::{
    CompareService, FunctionItems, KernelsService, OperatorCatalogService, OperatorItems,
    PrepareService, SnapshotServicePort,
};
use ryo_plan::KindCheckService;
use ryo_plan::lower::interface::{MergeServicePort, MergeSessionsServicePort};
use ryo_plan::lower::types::LowerParts;
use ryo_programs::load::interface::LoadServicePort;
use ryo_programs::selection::interface::SelectionServicePort as _;
use ryo_programs::selection::types::LoadParts;
use ryo_query::outbound::session_report::types::RoundTally;
use ryo_relations::{CatalogService, TermsService};
use ryo_replay::{Capture, ReplayError};
use ryo_ryoql::ryo_ql_syntax::service::{RyoQlSyntaxEnv, RyoQlSyntaxService};
use ryo_ryoql::{
    ProgramIdentityService, ProgramLineService, ProgramTextService, QuerySyntaxService,
    QueryTokensService,
};
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::interface::TableServicePort as _;
use ryo_tree::trees::interface::TreesServicePort as _;
use serde::Deserialize;

/// The two counter fields captured before the historical reporter consumed the tally.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Counters {
    /// Executed plan steps in the recorded round.
    step_runs: usize,
    /// Constructed nodes in the recorded round.
    nodes_made: usize,
}

/// Decode the two fields observed by the node counter event adapter.
pub(crate) fn captured_round(capture: &Capture) -> Result<RoundTally, ReplayError> {
    let counters: Counters = serde_json::from_slice(capture.file("session-counters.capture")?)
        .map_err(|error| ReplayError::new(error.to_string()))?;
    Ok(RoundTally {
        step_runs: counters.step_runs.into(),
        nodes_made: counters.nodes_made.into(),
        ..RoundTally::default()
    })
}

/// Real `RyoQlSyntaxEnv` for the captured program loader.
struct ReplaySyntaxEnv;
impl RyoQlSyntaxEnv for ReplaySyntaxEnv {
    type Documents = ProgramTextService<
        ProgramLineService<
            QuerySyntaxService<QueryTokensService<Self::Instruments>, Self::Instruments>,
            QueryTokensService<Self::Instruments>,
            Self::Instruments,
        >,
        ProgramIdentityService<Self::Instruments>,
        Self::Instruments,
    >;
    type Instruments = InnerOff;
}

/// Real merge session for the captured program loader.
struct ReplayLoadLowerEnv {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<InnerOff>,
    /// Recorder for merge and normalization.
    instruments: InnerOff,
}

impl MergeSessionsServicePort for ReplayLoadLowerEnv {
    fn merge(&self) -> impl MergeServicePort {
        let normalization = ryo_plan::factory::new(&self.instruments).canonical();
        ryo_plan::factory::new((
            &self.catalog,
            &self.operators,
            &self.instruments,
            normalization,
        ))
        .merge()
    }
}

/// Real loader shared by cache misses and the uncached corpus matrix.
pub(crate) fn real_loader() -> impl LoadServicePort {
    ryo_programs::factory::new(LoadParts {
        parse: ryo_ryoql::factory::new(
            RyoQlSyntaxService::<ReplaySyntaxEnv>::new(
                ProgramTextService::new(
                    ProgramLineService::new(
                        QuerySyntaxService::new(QueryTokensService::new(InnerOff), InnerOff),
                        QueryTokensService::new(InnerOff),
                        InnerOff,
                    ),
                    ProgramIdentityService::new(InnerOff),
                    InnerOff,
                ),
                InnerOff,
            ),
            InnerOff,
        ),
        lower: ryo_plan::factory::new(LowerParts {
            sessions: ReplayLoadLowerEnv {
                catalog: CatalogService,
                operators: OperatorCatalogService::new(OperatorItems::all(), InnerOff),
                instruments: InnerOff,
            },
            expand: {
                let arguments = ryo_plan::factory::new(InnerOff).arguments();
                let parsers = ryo_plan::factory::new((arguments.clone(), InnerOff)).parsers();
                let text = ryo_plan::factory::new((arguments.clone(), parsers.clone(), InnerOff))
                    .text_ops();
                let calls = ryo_plan::factory::new((arguments.clone(), parsers, text, InnerOff))
                    .operator_calls();
                ryo_plan::factory::new((
                    CatalogService,
                    OperatorCatalogService::new(OperatorItems::all(), InnerOff),
                    arguments,
                    calls,
                    InnerOff,
                ))
                .expansion()
            },
            kind_check: KindCheckService::new(
                CatalogService,
                CompareService::new(FunctionItems::all(), InnerOff),
                InnerOff,
            ),
            typing: ryo_plan::factory::new((
                ryo_relations::factory::new(InnerOff).catalog(),
                ryo_plan::factory::new(InnerOff).sessions(),
            ))
            .typing(),
            passes: ryo_plan::factory::new(InnerOff).passes(),
            partition: ryo_plan::factory::new(InnerOff).partition(),
            instruments: InnerOff,
        })
        .lower(),
        prepare: PrepareService::new(
            KernelsService::new(
                &OperatorCatalogService::new(OperatorItems::all(), InnerOff),
                CompareService::new(FunctionItems::all(), InnerOff),
                ryo_symbols::factory::new(InnerOff),
                InnerOff,
            ),
            ryo_symbols::factory::new(InnerOff),
            InnerOff,
        ),
        terms: TermsService,
        catalog: CatalogService,
        dictionaries: ryo_symbols::factory::new(InnerOff),
        instruments: InnerOff,
    })
    .loader()
}

/// Use the same worker configuration for the graph and both codec directions.
pub(crate) fn plan_snapshots(
    kit: impl Instruments,
) -> impl SnapshotServicePort + Clone + Send + Sync {
    let tables = ryo_table::factory::new(kit.clone(), IndexSpare::default());
    let trees = ryo_tree::factory::new(kit.clone(), tables.row_lookup());
    ryo_operators::factory::new(kit, trees.lookup().clone()).snapshots()
}
