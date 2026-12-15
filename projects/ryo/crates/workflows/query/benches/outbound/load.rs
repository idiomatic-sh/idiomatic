//! Replay the `load` outbound port adapter across all four corpora using real `ryo_programs::LoadService`.

use crate::outbound::corpus::memory::{
    CorpusFixture, InnerOff, expected_lines, load_corpus, matches_rows,
};
use instrumentation::Instruments;
use ryo_operators::{
    CompareService, KernelsService, OperatorCatalogService, PrepareService, RuleOrdinal,
};
use ryo_plan::lower::service::{LowerEnv, LowerParts, LowerService};
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{ArgumentsService, OperatorsService, ParsersService, TextOpsService};
use ryo_plan::{
    lower::errors::PlanError,
    lower::types::{PlanLoweringError, RuleId, RuleRole, WrittenText},
    partition::types::RuleCut,
};
use ryo_programs::load::service::{LoadEnv, LoadService};
use ryo_programs::{
    LoadedRules, ProgramSnapshots as _, ProgramsSnapshotFault, RuleRefusal, bases, program_cut,
    program_emit,
};
use ryo_query::outbound::load::factory::programs as programs_load;
use ryo_query::outbound::load::interface::LoadOutboundPort as _;
use ryo_query::outbound::load::types::{LoadGroup, LoadGroups, LoadPack, LoadRule};
use ryo_relations::{CatalogService, DescriptionService, TermsService};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::parse::service::ParseService;
use ryo_ryoql::ryo_ql_syntax::service::{
    RyoQlSyntaxEnv, RyoQlSyntaxService, query_module_catalog_try_new,
};
use ryo_ryoql::{QueryText, RuleText};
use std::marker::PhantomData;

/// Real `RyoQlSyntaxEnv` for `LoadReplay`.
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

/// Real `LowerEnv` for `LoadReplay`.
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

/// Real `ryo_programs::LoadEnv` for `LoadReplay`.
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

use crate::load_queries::real_ryoql_for_rule;

/// The captured rules, independent of the input text passed to the real loader.
#[derive(Eq, PartialEq)]
pub(crate) struct LoadExpected {
    /// Descriptor order determines the original rule ordinals.
    queries: Vec<String>,
    /// Summary from the reference run.
    summary: Vec<String>,
}

impl<Owner: ?Sized> ryo_replay::Counterexample<Owner> for LoadExpected {
    fn change(&mut self) -> Result<(), ReplayError> {
        ryo_replay::Counterexample::<Owner>::change(&mut self.summary)
    }
}

/// Inspect the returned programs before reporting the number of admissions.
fn verify_programs(expected: &LoadExpected, loaded: &[LoadedRules]) -> Result<String, ReplayError> {
    let [group] = loaded else {
        return Err(ReplayError::new(format!(
            "expected one loaded group, got {}",
            loaded.len()
        )));
    };
    let mut refused = group.refused.iter();
    let mut admitted = Vec::new();
    for (index, query) in expected.queries.iter().enumerate() {
        let ordinal = RuleOrdinal::from(u32::try_from(index).expect("small rule fixture"));
        if query == "???" {
            if !refused.next().is_some_and(|error| {
                error.rule == ordinal && matches!(&error.refusal,
                    RuleRefusal::Plan(PlanError::Unplanned(PlanLoweringError::Unread(reason))) if !reason.as_ref().is_empty()
                )
            }) {
                return Err(ReplayError::new(format!("missing parse refusal for {ordinal:?}")));
            }
            continue;
        }
        let (relation, subject, cut) = match query.as_str() {
            "filesystem.line-count" => ("filesystem.line-count", "lines", RuleCut::FileLocal),
            "cross_file" => ("filesystem.file", "path", RuleCut::ProjectOnly),
            other => return Err(ReplayError::new(format!("unknown load fixture {other}"))),
        };
        let emit = program_emit(&group.programs, ordinal);
        let inputs = bases(&group.programs, ordinal);
        let actual_cut = program_cut(&group.programs, ordinal);
        if emit.subject.as_ref() != subject
            || !matches!(emit.key.as_slice(), [key] if key.as_ref() == subject)
            || !matches!(inputs, [base] if base.name.as_ref() == relation)
            || !matches!(
                (&cut, actual_cut),
                (RuleCut::FileLocal, RuleCut::FileLocal)
                    | (RuleCut::ProjectOnly, RuleCut::ProjectOnly)
            )
        {
            return Err(ReplayError::new(format!(
                "wrong program for {ordinal:?}: {emit:?}, {inputs:?}, {actual_cut:?}"
            )));
        }
        admitted.push(ordinal);
    }
    if refused.next().is_some() {
        return Err(ReplayError::new("unexpected additional refusal"));
    }
    match ryo_programs::ProgramSnapshotService::new(
        prepared_snapshots(InnerOff),
        ryo_symbols::factory::new(InnerOff),
        InnerOff,
    )
    .snapshot_programs(&group.programs)
    {
        Ok(snapshot)
            if group.refused.is_empty()
                && snapshot
                    .admitted_index
                    .iter()
                    .map(|entry| entry.rule)
                    .eq(admitted.iter().copied())
                && snapshot
                    .emit_index
                    .iter()
                    .map(|entry| entry.rule)
                    .eq(admitted.iter().copied()) => {}
        Err(ProgramsSnapshotFault::HasRefusals) if !group.refused.is_empty() => {}
        _ => {
            return Err(ReplayError::new(
                "wrong admitted rules or refusal snapshot policy",
            ));
        }
    }
    Ok(format!(
        "query.load\tgroups={}\tadmitted={}\trefused={}",
        loaded.len(),
        admitted.len(),
        group.refused.len()
    ))
}

/// Prepared state for [`LoadReplay`].
pub(crate) struct LoadState<I> {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Recording measurement kit.
    kit: I,
}

/// Replay case for `LoadOutboundPort::load` backed by the real `ryo_programs::LoadService`.
pub(crate) struct LoadReplay<I>(PhantomData<I>);

impl<I> ReplayCase<I> for LoadReplay<I>
where
    I: Instruments + 'static,
{
    const OPERATION: OperationId = OperationId::new("query.load");
    type Prepared = LoadState<I>;
    type Expected = LoadExpected;
    type Output<'a>
        = Result<Vec<LoadedRules>, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = load_corpus(capture)?;
        let expected = expected_lines(capture, "query.load\t")?;
        let expected = LoadExpected {
            queries: fixture
                .rules
                .iter()
                .map(|spec| spec.query.clone())
                .collect(),
            summary: expected,
        };
        Ok(Preparation {
            prepared: LoadState { fixture, kit },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let real_loader = real_loader();
        let adapter = programs_load(real_loader, state.kit.clone());
        let catalog = query_module_catalog_try_new(Vec::new())
            .map_err(|err| ReplayError::new(format!("{err:?}")))?;
        let mut owned_ids = Vec::with_capacity(state.fixture.rules.len());
        let mut owned_texts = Vec::with_capacity(state.fixture.rules.len());
        for spec in &state.fixture.rules {
            let id = RuleId::try_from(WrittenText::from(spec.id.clone()))
                .map_err(|err| ReplayError::new(format!("{err:?}")))?;
            owned_ids.push(id);
            let source = real_ryoql_for_rule(&spec.query)
                .ok_or_else(|| ReplayError::new(format!("unknown fixture query {}", spec.query)))?;
            owned_texts.push(RuleText::Written(QueryText::from(source.to_owned())));
        }
        let rules: Vec<LoadRule<'_>> = owned_ids
            .iter()
            .zip(owned_texts.iter())
            .enumerate()
            .map(|(ix, (rule, text))| LoadRule {
                rule,
                role: RuleRole::Emits,
                text,
                parameters: &[],
                observes: &[],
                ordinal: RuleOrdinal::from(u32::try_from(ix).unwrap_or(u32::MAX)),
                tables: &[],
            })
            .collect();
        let pack = [LoadPack {
            modules: &catalog,
            rules: &rules,
        }];
        let group = [LoadGroup {
            packs: &pack,
            hosted: &[],
            languages: &[],
        }];
        Ok(adapter.load(LoadGroups { groups: &group }))
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual.and_then(|groups| verify_programs(expected, &groups)) {
            Ok(row) => matches_rows(checks, "query.load summary", &expected.summary, &[row]),
            Err(err) => checks.check("query.load summary", Err(err)),
        }
    }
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
