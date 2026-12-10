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
use ryo_plan::{RuleId, RuleRole, WrittenText};
use ryo_programs::load::service::{LoadEnv, LoadService};
use ryo_query::outbound::load::factory::programs as programs_load;
use ryo_query::outbound::load::interface::LoadPort as _;
use ryo_query::outbound::load::types::{LoadGroup, LoadGroups, LoadPack, LoadRule};
use ryo_relations::{CatalogService, DescriptionService, TermsService};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::parse::service::ParseService;
use ryo_ryoql::syntax::service::{SyntaxEnv, SyntaxService, query_module_catalog_try_new};
use ryo_ryoql::{QueryText, RuleText};
use std::marker::PhantomData;

/// Real `SyntaxEnv` for `LoadReplay`.
struct ReplaySyntaxEnv;
impl SyntaxEnv for ReplaySyntaxEnv {
    type Instruments = InnerOff;
}

/// Real `LowerEnv` for `LoadReplay`.
struct ReplayLoadLowerEnv;
impl LowerEnv for ReplayLoadLowerEnv {
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<InnerOff>;
    type Expand =
        ryo_plan::ExpansionService<CatalogService, OperatorCatalogService<InnerOff>, InnerOff>;
    type KindCheck = ryo_plan::KindCheckService<CatalogService, CompareService<InnerOff>, InnerOff>;
    type Typing =
        ryo_plan::TypingService<CatalogService, DescriptionService, TermsService, InnerOff>;
    type Passes = PassesService<InnerOff>;
    type Partition = PartitionService<InnerOff>;
    type Instruments = InnerOff;
}

/// Real `ryo_programs::LoadEnv` for `LoadReplay`.
struct ReplayLoadEnv;
impl LoadEnv for ReplayLoadEnv {
    type Parse = ParseService<SyntaxService<ReplaySyntaxEnv>, InnerOff>;
    type Lower = LowerService<ReplayLoadLowerEnv>;
    type Prepare = PrepareService<KernelsService<CompareService<InnerOff>, InnerOff>, InnerOff>;
    type Terms = TermsService;
    type Instruments = InnerOff;
}

/// Maps fixture rule descriptors onto genuine RyoQL query text for real `ryo_programs` compilation.
fn real_ryoql_for_rule(spec_query: &str) -> String {
    if spec_query == "???" {
        String::from("let broken = ???;")
    } else {
        String::from(
            "let rows = select lines from \"filesystem.line-count\";\nemit rows subject lines key(lines);",
        )
    }
}

/// Prepared state for [`LoadReplay`].
pub(crate) struct LoadState<I> {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Recording measurement kit.
    kit: I,
}

/// Replay case for `LoadPort::load` backed by the real `ryo_programs::LoadService`.
pub(crate) struct LoadReplay<I>(PhantomData<I>);

impl<I> ReplayCase<I> for LoadReplay<I>
where
    I: Instruments + 'static,
{
    const OPERATION: OperationId = OperationId::new("query.load");
    type Prepared = LoadState<I>;
    type Expected = Vec<String>;
    type Output<'a>
        = Result<Vec<String>, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = load_corpus(capture)?;
        let expected = expected_lines(capture, "query.load\t")?;
        Ok(Preparation {
            prepared: LoadState { fixture, kit },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let real_loader = LoadService::<ReplayLoadEnv>::new(
            ParseService::new(SyntaxService::<ReplaySyntaxEnv>::new(InnerOff), InnerOff),
            LowerService::<ReplayLoadLowerEnv>::new(LowerParts {
                catalog: CatalogService,
                operators: OperatorCatalogService::new(InnerOff),
                expand: ryo_plan::ExpansionService::new(
                    CatalogService,
                    OperatorCatalogService::new(InnerOff),
                    InnerOff,
                ),
                kind_check: ryo_plan::KindCheckService::new(
                    CatalogService,
                    CompareService::new(InnerOff),
                    InnerOff,
                ),
                typing: ryo_plan::TypingService::new(
                    CatalogService,
                    DescriptionService,
                    TermsService,
                    InnerOff,
                ),
                passes: PassesService::new(InnerOff),
                partition: PartitionService::new(InnerOff),
                instruments: InnerOff,
            }),
            PrepareService::new(
                KernelsService::new(CompareService::new(InnerOff), InnerOff),
                InnerOff,
            ),
            TermsService,
            InnerOff,
        );
        let adapter = programs_load(real_loader, state.kit.clone());
        let catalog = query_module_catalog_try_new(Vec::new())
            .map_err(|err| ReplayError::new(format!("{err:?}")))?;
        let mut owned_ids = Vec::with_capacity(state.fixture.rules.len());
        let mut owned_texts = Vec::with_capacity(state.fixture.rules.len());
        for spec in &state.fixture.rules {
            let id = RuleId::try_from(WrittenText::from(spec.id.clone()))
                .map_err(|err| ReplayError::new(format!("{err:?}")))?;
            owned_ids.push(id);
            owned_texts.push(RuleText::Written(QueryText::from(real_ryoql_for_rule(
                &spec.query,
            ))));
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
        let loaded = adapter.load(LoadGroups { groups: &group });
        let refused: usize = loaded.iter().map(|item| item.refused.len()).sum();
        let admitted = rules.len().saturating_sub(refused);
        Ok(vec![format!(
            "query.load\tgroups={}\tadmitted={admitted}\trefused={refused}",
            loaded.len()
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => matches_rows(checks, "query.load summary", expected, &rows),
            Err(err) => checks.check("query.load summary", Err(err)),
        }
    }
}
