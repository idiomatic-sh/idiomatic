//! Benchmark inputs shared by the load and reporting replays.

use crate::outbound::corpus::memory::InnerOff;
use ryo_operators::{CompareService, KernelsService, OperatorCatalogService, PrepareService};
use ryo_plan::lower::types::LowerParts;
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{ArgumentsService, OperatorsService, ParsersService, TextOpsService};
use ryo_programs::selection::interface::SelectionServicePort as _;
use ryo_query::outbound::session_report::types::RoundTally;
use ryo_relations::{CatalogService, TermsService};
use ryo_replay::{Capture, ReplayError};
use ryo_ryoql::ryo_ql_syntax::service::{RyoQlSyntaxEnv, RyoQlSyntaxService};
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
    type Documents = ryo_ryoql::ProgramTextService<
        ryo_ryoql::ProgramLineService<
            ryo_ryoql::QuerySyntaxService<
                ryo_ryoql::QueryTokensService<Self::Instruments>,
                Self::Instruments,
            >,
            ryo_ryoql::QueryTokensService<Self::Instruments>,
            Self::Instruments,
        >,
        ryo_ryoql::ProgramIdentityService<Self::Instruments>,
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

impl ryo_plan::lower::interface::MergeSessionsServicePort for ReplayLoadLowerEnv {
    fn merge(&self) -> impl ryo_plan::lower::interface::MergeServicePort {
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
pub(crate) fn real_loader() -> impl ryo_programs::load::interface::LoadServicePort {
    ryo_programs::factory::new(ryo_programs::selection::types::LoadParts {
        parse: ryo_ryoql::factory::new(
            RyoQlSyntaxService::<ReplaySyntaxEnv>::new(
                ryo_ryoql::ProgramTextService::new(
                    ryo_ryoql::ProgramLineService::new(
                        ryo_ryoql::QuerySyntaxService::new(
                            ryo_ryoql::QueryTokensService::new(InnerOff),
                            InnerOff,
                        ),
                        ryo_ryoql::QueryTokensService::new(InnerOff),
                        InnerOff,
                    ),
                    ryo_ryoql::ProgramIdentityService::new(InnerOff),
                    InnerOff,
                ),
                InnerOff,
            ),
            InnerOff,
        ),
        lower: ryo_plan::factory::new(LowerParts {
            sessions: ReplayLoadLowerEnv {
                catalog: CatalogService,
                operators: OperatorCatalogService::new(
                    ryo_operators::OperatorItems::all(),
                    InnerOff,
                ),
                instruments: InnerOff,
            },
            expand: {
                let arguments = ArgumentsService::new(InnerOff);
                let parsers = ParsersService::new(arguments.clone(), InnerOff);
                let text = TextOpsService::new(arguments.clone(), parsers.clone(), InnerOff);
                let calls = OperatorsService::new(arguments.clone(), parsers, text, InnerOff);
                ryo_plan::ExpansionService::new(
                    CatalogService,
                    OperatorCatalogService::new(ryo_operators::OperatorItems::all(), InnerOff),
                    arguments,
                    calls,
                    InnerOff,
                )
            },
            kind_check: ryo_plan::KindCheckService::new(
                CatalogService,
                CompareService::new(ryo_operators::FunctionItems::all(), InnerOff),
                InnerOff,
            ),
            typing: ryo_plan::factory::new((
                ryo_relations::factory::new(InnerOff),
                ryo_plan::factory::new(InnerOff).sessions(),
            ))
            .typing(),
            passes: PassesService::new(InnerOff),
            partition: PartitionService::new(InnerOff),
            instruments: InnerOff,
        })
        .lower(),
        prepare: PrepareService::new(
            KernelsService::new(
                &OperatorCatalogService::new(ryo_operators::OperatorItems::all(), InnerOff),
                CompareService::new(ryo_operators::FunctionItems::all(), InnerOff),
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
    kit: impl instrumentation::Instruments,
) -> impl ryo_operators::SnapshotServicePort + Clone + Send + Sync {
    use ryo_operators::worker::interface::WorkerServicePort as _;
    use ryo_table::table::interface::TableServicePort as _;
    use ryo_tree::trees::interface::TreesServicePort as _;
    let tables = ryo_table::factory::new(
        kit.clone(),
        ryo_table::row_lookup::types::IndexSpare::default(),
    );
    let trees = ryo_tree::factory::new(kit.clone(), tables.row_lookup());
    ryo_operators::factory::new(kit, trees.lookup().clone()).snapshots()
}
