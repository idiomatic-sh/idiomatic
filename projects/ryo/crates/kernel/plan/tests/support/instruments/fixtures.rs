//! Local collaborator fixtures for `ryo_plan` instrumentation contract tests.

use crate::graph as setup;
use crate::inputs;
use crate::recorder::EventLog;
use instrumentation::Instruments;
use instrumentation::Off;
use ryo_operators::operands::types::ProbeMark;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::StepNumber;
use ryo_plan::arguments::interface::ArgumentsServicePort;
use ryo_plan::expansion::interface::ExpandRequest;
use ryo_plan::expansion::interface::ExpansionServicePort;
use ryo_plan::expansion::types::RuleRole;
use ryo_plan::expansion::types::Steps;
use ryo_plan::lower::concepts::merge::interface::MergeServicePort;
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::interface::LowerServicePort;
use ryo_plan::lower::schema::RuleId;
use ryo_plan::lower::types::BindingNumber;
use ryo_plan::lower::types::BindingSlice;
use ryo_plan::lower::types::PackPrograms;
use ryo_plan::lower::types::PackRule;
use ryo_plan::lower::types::RuleContext;
use ryo_plan::lower::types::WorkerRule;
use ryo_plan::operators::interface::OperatorsServicePort;
use ryo_plan::typing::interface::TypingServicePort;
use ryo_plan::typing_sessions::interface::TypingSessionsServicePort;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::description::types::KindVocabularies;
use ryo_relations::description::types::KindVocabulary;
use ryo_relations::description::types::KindWord;
use ryo_relations::description::types::LanguageName;
use ryo_ryoql::check::interface::CheckServicePort as _;
use ryo_ryoql::check::types::CheckedQuery;
use ryo_ryoql::check::types::QueryRequest;
use ryo_ryoql::parse::interface::ParseServicePort as _;
use ryo_ryoql::query_tokens::types::QuerySourceId;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::schema::QueryBundle;
use ryo_ryoql::ryo_ql_syntax::schema::QueryModuleCatalog;
use ryo_ryoql::ryo_ql_syntax::schema::QueryModuleSource;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use ryo_ryoql::ryo_ql_syntax::types::QueryModuleText;
use ryo_table::table::types::Count;

pub(crate) fn standard_merge(
    merge: impl Instruments,
    normalization: impl Instruments,
) -> impl MergeServicePort + Send + Sync {
    setup::merge(
        setup::relations(Off),
        setup::operators(Off),
        merge,
        ryo_plan::lower::concepts::canonical::factory::new(normalization),
    )
}
pub(crate) fn plan_service(
    log: EventLog,
    merge: impl MergeServicePort + Send + Sync,
) -> impl LowerServicePort {
    let parts = setup::lower_parts(
        log.clone(),
        merge,
        setup::passes(log.clone()),
        setup::partition(log.clone()),
    );
    ryo_plan::lower::factory::new(
        log.clone(),
        parts,
        setup::stages(
            log.clone(),
            ryo_plan::lower::concepts::canonical::factory::new(log),
        ),
    )
}
/// Build neutral syntax kind vocabularies containing `alpha_node`.
pub(crate) fn alpha_kinds() -> KindVocabularies {
    KindVocabularies(vec![KindVocabulary {
        language: LanguageName::from(String::from("alpha")),
        kinds: vec![KindWord::from(String::from("alpha_node"))],
        fields: Vec::new(),
        fixed: Vec::new(),
    }])
}

/// Build a two-rule pack containing one accepted rule and one unknown-kind refused rule.
pub(crate) fn mixed_pack(valid_rule: &str, bad_kind_rule: &str) -> PackPrograms {
    let fragment = QueryModuleSource::try_from(QueryModuleText {
        id: "shared/filter".into(),
        text: "input nodes: relation<id: node,kind: symbol,file: file,span: span>;
param wanted: string;
output relation<id: node,file: file,span: span>;
let hits = select d.id,d.file,d.span from nodes as d where d.kind = $wanted;
return hits;
"
        .into(),
    })
    .expect("filter module");
    let catalog = QueryModuleCatalog::try_from(vec![fragment]).expect("filter catalog");
    let modules = ryo_ryoql::factory::new(setup::reader(Off), Off)
        .modules(&catalog)
        .expect("parsed filter module");
    PackPrograms {
        rules: vec![
            PackRule {
                rule: RuleId::try_from(WrittenText::from(String::from("rule-ok")))
                    .expect("rule id"),
                source: QuerySourceId::from(QueryView::from("rule-ok")),
                program: inputs::parse_rule(valid_rule),
                role: RuleRole::Emits,
                ordinal: RuleOrdinal::from(0_u32),
                context: RuleContext::default(),
            },
            PackRule {
                rule: RuleId::try_from(WrittenText::from(String::from("rule-bad")))
                    .expect("rule id"),
                source: QuerySourceId::from(QueryView::from("rule-bad")),
                program: inputs::parse_rule(bad_kind_rule),
                role: RuleRole::Emits,
                ordinal: RuleOrdinal::from(1_u32),
                context: RuleContext::default(),
            },
        ],
        fragments: modules,
    }
}

/// Build a single ordinary [`WorkerRule`] binding for rule ordinal 0.
pub(crate) fn first_worker_rule() -> Vec<WorkerRule> {
    vec![WorkerRule {
        binding: BindingNumber(Count::from(0_usize)),
        rule: RuleOrdinal::from(0_u32),
        given: Vec::new(),
        slice: BindingSlice::Ordinary,
    }]
}

/// Return binding 0 and step 0 coordinates for slot lookup verification.
pub(crate) fn first_binding_and_step() -> (BindingNumber, StepNumber) {
    (
        BindingNumber(Count::from(0_usize)),
        StepNumber::from(0_usize),
    )
}

/// Front-end check one query string through `ryo_ryoql::CheckService`.
pub(crate) fn check_query(source: &str) -> CheckedQuery {
    let checker = setup::checker(Off);
    let modules = QueryModuleCatalog::try_from(vec![]).expect("empty module catalog");
    checker
        .check(QueryRequest {
            text: RyoQlQuery::try_from(QueryBundle {
                id: "contract".into(),
                text: source.into(),
                catalog: &modules,
            })
            .expect("query text"),
            named: Vec::new(),
            hosted: Vec::new(),
            observations: Vec::new(),
        })
        .expect("contract query checks")
}

/// Wire the row parser and text builder to the same argument policy.
/// Attach the selected session owner to the standard query catalog.
pub(crate) fn typing_checker(
    kit: impl Instruments,
    sessions: impl TypingSessionsServicePort,
) -> impl TypingServicePort {
    let catalog = setup::relations(Off);
    let description = catalog.description();
    let terms = catalog.terms();
    ryo_plan::factory::new(catalog, description, terms, sessions, kit)
}

/// Collect all probe ordinals in step order.
pub(crate) fn probe_sides(steps: &Steps) -> Vec<usize> {
    steps[..]
        .iter()
        .filter_map(|call| {
            if let OperatorCall::Select(select) = call
                && let ProbeMark::Probed(side) = select.probe
            {
                Some(usize::from(side))
            } else {
                None
            }
        })
        .collect()
}

/// Expand both queries without first running any marking passes.
pub(crate) fn unmarked_steps(pack: &PackPrograms) -> Steps {
    let ops = setup::operators(Off);
    setup::expansion(setup::relations(Off), ops, Off)
        .expand(ExpandRequest {
            pack,
            hosted: &[],
            declared: &[],
            bound_observations: &[],
        })
        .steps
}

/// Build the real expansion graph with the supplied recorder.
pub(crate) fn pack_expander(log: EventLog) -> impl ExpansionServicePort {
    setup::expansion(setup::relations(Off), setup::operators(Off), log)
}

/// Inspect the projected columns of the first projection in an expanded pack.
pub(crate) fn projected(steps: &Steps) -> Vec<&str> {
    steps[..]
        .iter()
        .find_map(|call| {
            if let OperatorCall::Project(project) = call {
                Some(project.columns.iter().map(AsRef::as_ref).collect())
            } else {
                None
            }
        })
        .expect("project")
}

/// Inspect the literal cells of the first rows step in output order.
pub(crate) fn row_cells(steps: &Steps) -> Vec<Vec<&str>> {
    steps[..]
        .iter()
        .find_map(|call| {
            if let OperatorCall::Rows(rows) = call {
                let arguments = rows.as_ref();
                Some(
                    arguments
                        .rows
                        .iter()
                        .map(|row| row.cells.iter().map(AsRef::as_ref).collect())
                        .collect(),
                )
            } else {
                None
            }
        })
        .expect("rows")
}

/// Inspect the input and output names of a span-bounds call.
pub(crate) fn bounds(steps: &Steps) -> [&str; 3] {
    steps[..]
        .iter()
        .find_map(|call| {
            if let OperatorCall::SpanBounds(bounds) = call {
                Some([
                    bounds.span.as_ref(),
                    bounds.start_output.as_ref(),
                    bounds.end_output.as_ref(),
                ])
            } else {
                None
            }
        })
        .expect("span-bounds")
}
