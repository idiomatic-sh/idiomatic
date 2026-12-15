//! Benchmark inputs shared by the load and reporting replays.

use crate::outbound::corpus::memory::InnerOff;
use instrumentation::Instruments;
use ryo_operators::{CompareService, KernelsService, OperatorCatalogService, PrepareService};
use ryo_plan::lower::service::{LowerEnv, LowerParts, LowerService};
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{ArgumentsService, OperatorsService, ParsersService, TextOpsService};
use ryo_programs::load::service::{LoadEnv, LoadService};
use ryo_query::outbound::session_report::types::RoundTally;
use ryo_relations::{CatalogService, DescriptionService, TermsService};
use ryo_replay::{Capture, ReplayError};
use ryo_ryoql::parse::service::ParseService;
use ryo_ryoql::ryo_ql_syntax::service::{RyoQlSyntaxEnv, RyoQlSyntaxService};
use serde::Deserialize;
use std::marker::PhantomData;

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

/// Real `LowerEnv` for the captured program loader.
struct ReplayLoadLowerEnv {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<InnerOff>,
    /// Recorder for merge and normalization.
    instruments: InnerOff,
}
impl LowerEnv for ReplayLoadLowerEnv {
    type Expand = ryo_plan::ExpansionService<
        CatalogService,
        OperatorCatalogService<InnerOff>,
        ArgumentsService<InnerOff>,
        OperatorsService<
            ArgumentsService<InnerOff>,
            ParsersService<ArgumentsService<InnerOff>, InnerOff>,
            TextOpsService<
                ArgumentsService<InnerOff>,
                ParsersService<ArgumentsService<InnerOff>, InnerOff>,
                InnerOff,
            >,
            InnerOff,
        >,
        InnerOff,
    >;
    type KindCheck = ryo_plan::KindCheckService<CatalogService, CompareService<InnerOff>, InnerOff>;
    type Typing = ryo_plan::TypingService<
        CatalogService,
        DescriptionService,
        TermsService,
        ryo_plan::factory::QuerySessions<InnerOff>,
    >;
    type Passes = PassesService<InnerOff>;
    type Partition = PartitionService<InnerOff>;
    type Instruments = InnerOff;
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

/// Real `ryo_programs::LoadEnv` for the captured program loader.
struct ReplayLoadEnv<D>(PhantomData<fn() -> D>);
impl<D: ryo_symbols::intern::interface::InternServicePort<Instruments = InnerOff>> LoadEnv
    for ReplayLoadEnv<D>
{
    type Dictionaries = D;
    type Parse = ParseService<RyoQlSyntaxService<ReplaySyntaxEnv>, InnerOff>;
    type Lower = LowerService<ReplayLoadLowerEnv>;
    type Prepare =
        PrepareService<KernelsService<CompareService<InnerOff>, InnerOff, D>, InnerOff, D>;
    type Terms = TermsService;
    type Instruments = InnerOff;
}

/// Real loader shared by cache misses and the uncached corpus matrix.
pub(crate) fn real_loader() -> impl ryo_programs::Load {
    LoadService::<ReplayLoadEnv<_>>::new(
        ParseService::new(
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
        ryo_plan::factory::new(LowerParts {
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
                CatalogService,
                DescriptionService,
                TermsService,
                ryo_plan::factory::QuerySessions(InnerOff),
            ))
            .typing(),
            passes: PassesService::new(InnerOff),
            partition: PartitionService::new(InnerOff),
            instruments: InnerOff,
        })
        .lower(),
        PrepareService::new(
            KernelsService::new(
                &OperatorCatalogService::new(ryo_operators::OperatorItems::all(), InnerOff),
                CompareService::new(ryo_operators::FunctionItems::all(), InnerOff),
                ryo_symbols::factory::new(InnerOff),
                InnerOff,
            ),
            ryo_symbols::factory::new(InnerOff),
            InnerOff,
        ),
        TermsService,
        ryo_symbols::factory::new(InnerOff),
        InnerOff,
    )
}

/// Bind node and prefix conversion to the same format and recorder.
#[must_use = "keep the configured graph"]
pub(crate) fn prepared_snapshots<I>(
    kit: I,
) -> impl ryo_operators::PreparedSnapshots + Clone + Send + Sync
where
    I: Instruments,
{
    let steps = ryo_operators::StepSnapshotService::new(kit.clone());
    let patterns = ryo_operators::PatternSnapshotService::new(kit.clone());
    let prefixes = ryo_operators::PrefixSnapshotService::new(steps.clone(), patterns, kit.clone());
    ryo_operators::PreparedSnapshotService::new(steps, prefixes, kit)
}
