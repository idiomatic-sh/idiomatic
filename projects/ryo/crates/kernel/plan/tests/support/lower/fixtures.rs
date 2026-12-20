use crate::cases::TestEventLog;
use crate::cases_test::graph;
use crate::expansion::types::RuleRole;
use crate::lower::errors::WrittenText;
use crate::lower::interface::LowerServicePort;
use crate::lower::schema::RuleId;
use crate::lower::types::PackPrograms;
use crate::lower::types::PackRule;
use crate::lower::types::RuleContext;
use crate::typing::types::ClosedWordSet;
use crate::typing::types::NativeEdges;
use crate::typing::types::StepLabel;
use crate::typing::types::TypedStep;
use crate::typing::types::TypingState;
use instrumentation::Off;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::types::NameRef;
use ryo_relations::catalog::types::RelationLookup;
use ryo_relations::catalog::types::RowScope;
use ryo_relations::catalog::types::TreeReading;
use ryo_relations::description::interface::DescriptionServicePort as _;
use ryo_relations::description::types::ColumnDescription;
use ryo_relations::description::types::RelationName;
use ryo_relations::terms::interface::TermsServicePort as _;
use ryo_relations::terms::types::Vocabulary;
use ryo_ryoql::check::types::CheckedQuery;
use ryo_ryoql::parse::interface::ParseServicePort as _;
use ryo_ryoql::parse::types::ParsedModules;
use ryo_ryoql::parse::types::RuleProgram;
use ryo_ryoql::parse::types::RuleText;
use ryo_ryoql::query_syntax::types::ArgumentValue;
use ryo_ryoql::query_syntax::types::Expression;
use ryo_ryoql::query_syntax::types::Joining;
use ryo_ryoql::query_syntax::types::SourceReference;
use ryo_ryoql::query_tokens::types::QuerySourceId;
use ryo_ryoql::query_tokens::types::QueryText;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::{
    schema::{QueryModuleCatalog, QueryModuleSource},
    types::QueryModuleText,
};
use ryo_table::table::types::ColumnName;
use std::collections::HashMap;

pub(crate) fn lower_service() -> impl LowerServicePort {
    graph::lower_with(
        Off,
        ryo_plan::lower::concepts::canonical::factory::new(Off),
        graph::passes(Off),
        graph::partition(Off),
    )
}

/// Build a lowerer recording all plan events into `log`.
pub(crate) fn recording_lower_service(log: &TestEventLog) -> impl LowerServicePort {
    graph::lower_with(
        log.clone(),
        ryo_plan::lower::concepts::canonical::factory::new(log.clone()),
        graph::passes(log.clone()),
        graph::partition(log.clone()),
    )
}

/// Collect every relation name referenced anywhere in `query`.
fn query_relation_names(query: &CheckedQuery) -> Vec<NameRef<'_>> {
    let mut names = Vec::new();
    for step in &query.linked.steps {
        match &step.expression {
            Expression::Select(select) => {
                if let SourceReference::Relation(rel) = &select.from.reference {
                    names.push(NameRef::from(rel.as_ref()));
                }
                if let Joining::Joined(join) = &select.join
                    && let SourceReference::Relation(rel) = &join.source.reference
                {
                    names.push(NameRef::from(rel.as_ref()));
                }
            }
            Expression::Call(call) => {
                for arg in &call.arguments {
                    if let ArgumentValue::Text(rel) = &arg.value {
                        names.push(NameRef::from(rel.as_ref()));
                    }
                }
            }
        }
    }
    for contract in &query.linked.fragment_contracts {
        for input in &contract.inputs {
            if let ArgumentValue::Text(rel) = &input.value {
                names.push(NameRef::from(rel.as_ref()));
            }
        }
    }
    for obs in &query.observations {
        names.push(NameRef::from(obs.name.as_ref()));
    }
    names
}

/// Build a pre-resolved [`TypingState`] backed by the built-in catalog, descriptions, and terms.
pub(crate) fn typing_state(query: &CheckedQuery) -> TypingState<'_> {
    let catalog = graph::relations(Off);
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
            name: StepLabel::Input,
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
                        words: terms.words_of(block).0,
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
                name: StepLabel::Input,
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
    let parser = ryo_ryoql::factory::new(graph::reader(Off), Off);
    let rule_text = RuleText::Written(QueryText::from(source.to_owned()));
    parser
        .rules(&[&rule_text])
        .0
        .into_iter()
        .next()
        .expect("one parsed rule")
}

/// Parse a slice of `(module_id, source)` fragment documents.
pub(crate) fn parse_modules(modules: &[(&str, &str)]) -> ParsedModules {
    let parser = ryo_ryoql::factory::new(graph::reader(Off), Off);
    let catalog = QueryModuleCatalog::try_from(
        modules
            .iter()
            .map(|&(id, src)| {
                QueryModuleSource::try_from(QueryModuleText {
                    id: id.into(),
                    text: src.into(),
                })
                .expect("valid fixture module")
            })
            .collect::<Vec<_>>(),
    )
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
