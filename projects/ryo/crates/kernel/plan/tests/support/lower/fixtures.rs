//! Construct the lowering graph for the crate’s unit tests.
use crate::cases::{TestEventLog, TestSyntaxEnv, grammar};

use crate::lower::interface::CanonicalServicePort;
use crate::lower::types::LowerParts;
use crate::lower::types::{PackPrograms, PackRule, RuleContext, RuleId, RuleRole, WrittenText};
use crate::partition::service::PartitionService;
use crate::passes::service::PassesService;
use crate::typing::types::{ClosedWordSet, NativeEdges, TypedStep, TypingState};
use instrumentation::{Instruments, Off};
use ryo_operators::{CompareService, OperatorCatalogService, RuleOrdinal, StepScope};
use ryo_relations::description::types::ColumnDescription;
use ryo_relations::{
    CatalogService,
    catalog::interface::Catalog as _,
    catalog::interface::CatalogServicePort as _,
    catalog::types::{NameRef, RelationLookup, RowScope, TreeReading},
    description::interface::Description as _,
    description::types::RelationName,
    terms::interface::TermsServicePort as _,
    terms::types::Vocabulary,
};
use ryo_ryoql::check::service::observation_binding_name_text;
use ryo_ryoql::parse::interface::ParseServicePort as _;
use ryo_ryoql::ryo_ql_syntax::service::{
    query_module_catalog_try_new, query_module_source_try_new, written_literal_text,
    written_relation_text,
};
use ryo_ryoql::{
    ArgumentValue, CheckedQuery, Expression, Joining, ParsedModules, QuerySourceId, QueryText,
    QueryView, RuleProgram, RuleText, RyoQlSyntaxService, SourceReference,
};
use ryo_table::table::types::ColumnName;
use std::collections::HashMap;

/// Components selected for one planner, shared across all its merge sessions.
struct PlannerFixture<I, N> {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<Off>,
    /// Recorder for the merge session itself.
    instruments: I,
    /// Normalization service bound at fixture construction.
    normalization: N,
}

impl<I, N> crate::lower::interface::MergeSessionsServicePort for PlannerFixture<I, N>
where
    I: Instruments,
    N: CanonicalServicePort + Clone + Send + Sync,
{
    fn merge(&self) -> impl crate::lower::interface::MergeServicePort {
        crate::factory::new((
            &self.catalog,
            &self.operators,
            &self.instruments,
            self.normalization.clone(),
        ))
        .merge()
    }
}

/// Assemble the production lowerer with the test's selected normalization, passes and partition.
pub(crate) fn lower_with<I, N, P, R>(
    kit: I,
    normalization: N,
    passes: P,
    partition: R,
) -> impl crate::lower::interface::LowerServicePort
where
    I: Instruments,
    N: CanonicalServicePort + Clone + Send + Sync,
    P: crate::passes::interface::Passes,
    R: crate::partition::interface::Partition,
{
    crate::factory::new(lower_parts(kit, normalization, passes, partition)).lower()
}

/// Select the same graph for the local contract and the public composition boundary.
pub(crate) fn lower_parts<I, N, P, R>(
    kit: I,
    normalization: N,
    passes: P,
    partition: R,
) -> LowerParts<
    impl crate::lower::interface::MergeSessionsServicePort,
    FixtureExpansion<I>,
    impl crate::kind_check::interface::KindCheck,
    impl crate::typing::interface::TypingServicePort,
    P,
    R,
    I,
>
where
    I: Instruments,
    N: CanonicalServicePort + Clone + Send + Sync,
    P: crate::passes::interface::Passes,
    R: crate::partition::interface::Partition,
{
    let operators = OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off);
    LowerParts {
        sessions: PlannerFixture {
            catalog: CatalogService,
            operators: operators.clone(),
            instruments: kit.clone(),
            normalization,
        },
        expand: expansion(CatalogService, operators, kit.clone()),
        kind_check: crate::KindCheckService::new(
            CatalogService,
            CompareService::new(ryo_operators::FunctionItems::all(), Off),
            kit.clone(),
        ),
        typing: crate::factory::new((
            ryo_relations::factory::new(kit.clone()),
            crate::factory::new(kit.clone()).sessions(),
        ))
        .typing(),
        passes,
        partition,
        instruments: kit,
    }
}

/// Build a lowerer with real lower-layer services and `Off` instrumentation.
pub(crate) fn lower_service() -> impl crate::lower::interface::LowerServicePort {
    lower_with(
        Off,
        crate::factory::new(&Off).canonical(),
        PassesService::new(Off),
        PartitionService::new(Off),
    )
}

/// Build a lowerer recording all plan events into `log`.
pub(crate) fn recording_lower_service(
    log: &TestEventLog,
) -> impl crate::lower::interface::LowerServicePort {
    lower_with(
        log.clone(),
        crate::factory::new(log).canonical(),
        PassesService::new(log.clone()),
        PartitionService::new(log.clone()),
    )
}

/// Collect every relation name referenced anywhere in `query`.
fn query_relation_names(query: &CheckedQuery) -> Vec<NameRef<'_>> {
    let mut names = Vec::new();
    for step in &query.linked.steps {
        match &step.expression {
            Expression::Select(select) => {
                if let SourceReference::Relation(rel) = &select.from.reference {
                    names.push(NameRef::from(<&str>::from(written_relation_text(rel))));
                }
                if let Joining::Joined(join) = &select.join
                    && let SourceReference::Relation(rel) = &join.source.reference
                {
                    names.push(NameRef::from(<&str>::from(written_relation_text(rel))));
                }
            }
            Expression::Call(call) => {
                for arg in &call.arguments {
                    if let ArgumentValue::Text(rel) = &arg.value {
                        names.push(NameRef::from(<&str>::from(written_literal_text(rel))));
                    }
                }
            }
        }
    }
    for contract in &query.linked.fragment_contracts {
        for input in &contract.inputs {
            if let ArgumentValue::Text(rel) = &input.value {
                names.push(NameRef::from(<&str>::from(written_literal_text(rel))));
            }
        }
    }
    for obs in &query.observations {
        names.push(NameRef::from(<&str>::from(observation_binding_name_text(
            &obs.name,
        ))));
    }
    names
}

/// Build a pre-resolved [`TypingState`] backed by the built-in catalog, descriptions, and terms.
pub(crate) fn typing_state(query: &CheckedQuery) -> TypingState<'_> {
    let catalog = ryo_relations::factory::new(Off);
    let description = catalog.description();
    let terms = catalog.terms();
    let mut steps = Vec::with_capacity(query.hosted.len() + query.linked.steps.len());
    for host in &query.hosted {
        let fields = host
            .columns
            .iter()
            .map(|col| ColumnDescription {
                name: ColumnName::from(col.name.as_ref().to_owned()),
                kind: catalog.host_cell_kind(col.kind),
                words: Vocabulary::Open,
            })
            .collect();
        steps.push(TypedStep {
            name: None,
            fields,
            scope: StepScope::CrossFile,
            native_edges: NativeEdges::Other,
        });
    }
    let mut catalog_steps = HashMap::new();
    let mut closed_words = HashMap::new();
    for name in query_relation_names(query) {
        let key = RelationName::from(<&str>::from(name).to_owned());
        if catalog_steps.contains_key(&key) {
            continue;
        }
        let RelationLookup::Found(rel) = catalog.relation_named(name) else {
            continue;
        };
        let fields: Vec<ColumnDescription> = catalog
            .columns(rel)
            .iter()
            .map(|&col| {
                let col_name: &str = catalog.column_name(col).into();
                let words = description.vocabulary_of(col);
                if let Vocabulary::Closed(block) = words {
                    let _entry = closed_words.entry(block).or_insert_with(|| ClosedWordSet {
                        owner: terms.owner_of(block),
                        words: terms.words_of(block),
                    });
                }
                ColumnDescription {
                    name: ColumnName::from(col_name.to_owned()),
                    kind: catalog.kind(col),
                    words,
                }
            })
            .collect();
        let scope = match catalog.scope_of(rel) {
            RowScope::File => StepScope::PerFile,
            RowScope::Project => StepScope::CrossFile,
        };
        let native_edges = if catalog.tree_reading(rel) == TreeReading::Edges {
            NativeEdges::Native
        } else {
            NativeEdges::Other
        };
        let _prev = catalog_steps.insert(
            key,
            TypedStep {
                name: None,
                fields,
                scope,
                native_edges,
            },
        );
    }
    TypingState {
        query,
        catalog_steps,
        closed_words,
        steps,
        span: query.linked.emit.span,
    }
}

/// Parse one RyoQL rule document.
pub(crate) fn parse_rule(source: &str) -> RuleProgram {
    let parser = ryo_ryoql::factory::new(
        RyoQlSyntaxService::<TestSyntaxEnv>::new(grammar(), Off),
        Off,
    );
    let rule_text = RuleText::Written(QueryText::from(source.to_owned()));
    parser
        .rules(&[&rule_text])
        .into_iter()
        .next()
        .expect("one parsed rule")
}

/// Parse a slice of `(module_id, source)` fragment documents.
pub(crate) fn parse_modules(modules: &[(&str, &str)]) -> ParsedModules {
    let parser = ryo_ryoql::factory::new(
        RyoQlSyntaxService::<TestSyntaxEnv>::new(grammar(), Off),
        Off,
    );
    let catalog = query_module_catalog_try_new(modules.iter().map(|&(id, src)| {
        query_module_source_try_new(id.into(), src.into()).expect("valid fixture module")
    }))
    .expect("distinct fixture module ids");
    parser.modules(&catalog).expect("parsed fixture modules")
}

/// Build a `PackRule` with default context and `Emits` role.
pub(crate) fn pack_rule(ordinal: u32, id: &str, source: &str) -> PackRule {
    PackRule {
        rule: RuleId::try_from(WrittenText::from(id.to_owned())).expect("valid rule id"),
        source: QuerySourceId::from(QueryView::from(id)),
        program: parse_rule(source),
        role: RuleRole::Emits,
        ordinal: RuleOrdinal::from(ordinal),
        context: RuleContext::default(),
    }
}

/// Build a single-rule pack with no fragments.
pub(crate) fn single_pack(id: &str, source: &str) -> PackPrograms {
    PackPrograms {
        rules: vec![pack_rule(0, id, source)],
        fragments: parse_modules(&[]),
    }
}

// Unit tests, contracts and replays mirror this wiring so each target selects its recorder.
/// Structured argument parser selected for these fixtures.
type FixtureParsers<I> = crate::ParsersService<crate::ArgumentsService<I>, I>;

/// Operator builders sharing the fixture's recorder.
type FixtureCalls<I> = crate::OperatorsService<
    crate::ArgumentsService<I>,
    FixtureParsers<I>,
    crate::TextOpsService<crate::ArgumentsService<I>, FixtureParsers<I>, I>,
    I,
>;

/// Plan expansion selected for these fixtures.
type FixtureExpansion<I> = crate::ExpansionService<
    CatalogService,
    OperatorCatalogService<Off>,
    crate::ArgumentsService<I>,
    FixtureCalls<I>,
    I,
>;

/// Wire the row parser and text builder to the same argument policy.
pub(crate) fn operator_calls<I>(arguments: crate::ArgumentsService<I>, kit: I) -> FixtureCalls<I>
where
    I: Instruments,
{
    let parsers = crate::ParsersService::new(arguments.clone(), kit.clone());
    let text = crate::TextOpsService::new(arguments.clone(), parsers.clone(), kit.clone());
    crate::OperatorsService::new(arguments, parsers, text, kit)
}

/// Build the fixture expander with the selected instruments.
pub(crate) fn expansion<I>(
    catalog: CatalogService,
    operators: OperatorCatalogService<Off>,
    kit: I,
) -> FixtureExpansion<I>
where
    I: Instruments,
{
    let arguments = crate::ArgumentsService::new(kit.clone());
    let calls = operator_calls(arguments.clone(), kit.clone());
    crate::ExpansionService::new(catalog, operators, arguments, calls, kit)
}

/// Check that reading the rule through the selected parser keeps its authored slot.
#[test]
fn pack_fixture_preserves_the_supplied_ordinal() {
    for ordinal in [0_u32, 17] {
        let rule = pack_rule(ordinal, "sample", crate::cases::ALPHA_ROOT_QUERY);
        assert_eq!(u32::from(rule.ordinal), ordinal);
        assert_eq!(rule.role, RuleRole::Emits);
    }
}
