//! Syntax kind vocabulary checking over lowered steps.
use crate::expansion::types::PlanRelation;
use crate::expansion::types::RelationSource;
use crate::kind_check::constants::{FIELD_COLUMN, KIND_COLUMN};
use crate::kind_check::interface::KindCheckServicePort;
use crate::kind_check::types::{AskedKind, KindTest, KindVerdict, VocabularyColumn};
use crate::lower::constants::PlanPoint;
use crate::lower::errors::{UnknownField, UnknownKind};
use instrumentation::Instruments;
use ryo_operators::compare::interface::CompareServicePort;
use ryo_operators::compare::types::Comparator;
use ryo_operators::compare::types::Function;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::PredicateOutcome;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::operands::types::{RowCondition, SelectedColumns};
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::catalog::types::TreeReading;
use ryo_relations::description::types::KindVocabularies;
use ryo_relations::description::types::{FieldWord, KindWord};
use ryo_ryoql::query_tokens::types::QueryView;

/// A catalog source that exposes a provider vocabulary.
struct VocabularySource<'a> {
    /// Written alias in this select.
    alias: &'a SourceAlias,
    /// Projected name at the current step.
    name: QueryView<'a>,
    /// Vocabulary exposed by the source.
    column: VocabularyColumn,
}

/// Default [`KindCheckServicePort`] implementation backed by injected collaborators and `Instruments`.
#[derive(Debug)]
pub(super) struct KindCheckService<C, M, I> {
    /// `CatalogServicePort` lookup for built-in relation tree readings.
    catalog: C,
    /// Comparison binder for pattern kind checks.
    compare: M,
    /// Measuring adapter for `plan.kind_check`.
    instruments: I,
}

impl<C, M, I> KindCheckService<C, M, I>
where
    C: CatalogServicePort,
    M: CompareServicePort,
    I: Instruments,
{
    /// Construct the kind check service with its collaborators and measuring adapter.
    #[must_use = "Constructing KindCheckService has no effect unless the service is used."]
    pub(super) const fn new(catalog: C, compare: M, instruments: I) -> Self {
        Self {
            catalog,
            compare,
            instruments,
        }
    }

    /// Check every asked kind word in `steps` against `vocabularies`.
    fn check_steps(
        &self,
        steps: &[OperatorCall],
        relations: &[PlanRelation],
        vocabularies: &KindVocabularies,
    ) -> KindVerdict {
        for ask in self.asked_kinds(steps, relations) {
            if self.matches_word(&ask, vocabularies) == PredicateOutcome::Fails {
                let languages = vocabularies
                    .0
                    .iter()
                    .map(|vocabulary| vocabulary.language.clone())
                    .collect();
                return match ask.column {
                    VocabularyColumn::Kind => KindVerdict::Unknown(UnknownKind {
                        word: ask.word,
                        languages,
                    }),
                    VocabularyColumn::Field => KindVerdict::UnknownField(UnknownField {
                        word: FieldWord::from(String::from(ask.word)),
                        languages,
                    }),
                };
            }
        }
        KindVerdict::Known
    }

    /// Collect all kind-column words compared by `steps` in written walk order.
    fn asked_kinds(&self, steps: &[OperatorCall], relations: &[PlanRelation]) -> Vec<AskedKind> {
        let mut found = Vec::new();
        let mut outputs: Vec<Vec<(QueryView<'_>, VocabularyColumn)>> =
            Vec::with_capacity(steps.len());
        for step in steps {
            let mut columns = Vec::new();
            if let OperatorCall::Base(input) = step {
                let index = usize::try_from(u32::from(*input)).unwrap_or(usize::MAX);
                if let Some(PlanRelation {
                    source: RelationSource::Catalog(relation),
                    ..
                }) = relations.get(index)
                {
                    match self.catalog.tree_reading(*relation) {
                        TreeReading::Nodes => {
                            columns.push((KIND_COLUMN.into(), VocabularyColumn::Kind));
                        }
                        TreeReading::Edges => {
                            columns.push((FIELD_COLUMN.into(), VocabularyColumn::Field));
                        }
                        TreeReading::Places | TreeReading::TokenLinks | TreeReading::Filled => {}
                    }
                }
            }
            if let OperatorCall::Select(select) = step {
                let mut sources = Vec::new();
                for source in &select.sources {
                    if let Some(input) = outputs.get(usize::from(source.step)) {
                        sources.extend(input.iter().map(|&(name, column)| VocabularySource {
                            alias: &source.alias,
                            name,
                            column,
                        }));
                    }
                }
                if let RowCondition::Tested(condition) = &select.condition {
                    walk_expression(condition.as_ref(), select, &sources, &mut found);
                }
                match &select.columns {
                    SelectedColumns::All => {
                        columns.extend(sources.iter().map(|source| (source.name, source.column)));
                    }
                    SelectedColumns::Items(items) => {
                        for item in items.as_ref() {
                            if let Some(column) = vocabulary_column(&item.value, select, &sources) {
                                columns.push((item.name.as_ref().into(), column));
                            }
                        }
                    }
                }
            }
            outputs.push(columns);
        }
        found
    }

    /// Test the literal or bound pattern against its own provider vocabulary.
    fn matches_word(&self, ask: &AskedKind, vocabularies: &KindVocabularies) -> PredicateOutcome {
        let pattern = match ask.test {
            KindTest::Exact => None,
            KindTest::Pattern(function) => {
                let Ok(bound) = self
                    .compare
                    .bind(function, ask.word.as_ref().as_bytes().into())
                else {
                    return PredicateOutcome::Fails;
                };
                Some(bound)
            }
        };
        let matches = |word: QueryView<'_>| match &pattern {
            None => <&str>::from(word) == ask.word.as_ref(),
            Some(bound) => {
                self.compare
                    .holds(bound, <&str>::from(word).as_bytes().into())
                    == PredicateOutcome::Holds
            }
        };
        if vocabularies.0.iter().any(|vocabulary| match ask.column {
            VocabularyColumn::Kind => vocabulary
                .kinds
                .iter()
                .any(|kind| matches(kind.as_ref().into())),
            VocabularyColumn::Field => vocabulary
                .fields
                .iter()
                .any(|field| matches(field.as_ref().into())),
        }) {
            PredicateOutcome::Holds
        } else {
            PredicateOutcome::Fails
        }
    }
}

impl<C, M, I> KindCheckServicePort for KindCheckService<C, M, I>
where
    C: CatalogServicePort + Send + Sync,
    M: CompareServicePort + Send + Sync,
    I: Instruments,
{
    fn check(
        &self,
        steps: &[OperatorCall],
        relations: &[PlanRelation],
        vocabularies: &KindVocabularies,
    ) -> KindVerdict {
        let start = self.instruments.enter(PlanPoint::KindCheck.into());
        let verdict = self.check_steps(steps, relations, vocabularies);
        self.instruments.leave(start, &[]);
        verdict
    }
}

/// Resolve a column only on a catalog node or edge source.
fn vocabulary_column(
    expr: &PlanExpression,
    select: &SelectArguments,
    sources: &[VocabularySource<'_>],
) -> Option<VocabularyColumn> {
    let PlanExpression::Column(read) = expr else {
        return None;
    };
    let source = sources.iter().find(|source| {
        <&str>::from(source.name) == read.column.as_ref()
            && match &read.alias {
                SourceAlias::Written(_) => source.alias == &read.alias,
                SourceAlias::Unwritten => select.sources.len() == 1,
            }
    })?;
    Some(source.column)
}

/// Extract literal kind words from a constant expression or list.
fn collect_texts(expr: &PlanExpression, out: &mut Vec<KindWord>) {
    match expr {
        PlanExpression::Literal(constant) => collect_constant_texts(constant, out),
        PlanExpression::List(items) => {
            for item in items {
                collect_texts(item, out);
            }
        }
        PlanExpression::And(_)
        | PlanExpression::Call(_)
        | PlanExpression::Column(_)
        | PlanExpression::Compare(_)
        | PlanExpression::In(_)
        | PlanExpression::Not(_)
        | PlanExpression::NotIn(_)
        | PlanExpression::Number(_)
        | PlanExpression::Or(_) => {}
    }
}

/// Extract literal kind words from a constant or nested constant list.
fn collect_constant_texts(constant: &PlanConstant, out: &mut Vec<KindWord>) {
    match constant {
        PlanConstant::Text(text) => out.push(KindWord::from(text.as_ref().to_owned())),
        PlanConstant::List(items) => {
            for item in items {
                collect_constant_texts(item, out);
            }
        }
        PlanConstant::Number(_) | PlanConstant::Map(_) | PlanConstant::Absent => {}
    }
}

/// Append all text literals in `value` under `test`.
fn push_asks(
    column: VocabularyColumn,
    test: KindTest,
    value: &PlanExpression,
    found: &mut Vec<AskedKind>,
) {
    let mut words = Vec::new();
    collect_texts(value, &mut words);
    found.extend(
        words
            .into_iter()
            .map(|word| AskedKind { column, test, word }),
    );
}

/// Walk a select condition collecting asked kind comparisons in evaluation order.
fn walk_expression(
    expr: &PlanExpression,
    select: &SelectArguments,
    sources: &[VocabularySource<'_>],
    found: &mut Vec<AskedKind>,
) {
    match expr {
        PlanExpression::Compare(comparison) => {
            if !matches!(
                comparison.comparator,
                Comparator::Equal | Comparator::NotEqual
            ) {
                return;
            }
            match (
                vocabulary_column(&comparison.left, select, sources),
                vocabulary_column(&comparison.right, select, sources),
            ) {
                (Some(column), _) => push_asks(column, KindTest::Exact, &comparison.right, found),
                (None, Some(column)) => {
                    push_asks(column, KindTest::Exact, &comparison.left, found);
                }
                (None, None) => {}
            }
        }
        PlanExpression::In(pair) | PlanExpression::NotIn(pair) => {
            if let Some(column) = vocabulary_column(&pair.left, select, sources) {
                push_asks(column, KindTest::Exact, &pair.right, found);
            }
        }
        PlanExpression::Call(call) => {
            if !matches!(
                call.function,
                Function::GlobAny | Function::StartsWith | Function::EndsWith | Function::Matches
            ) {
                return;
            }
            if let [value, pattern] = call.arguments.as_slice()
                && let Some(column) = vocabulary_column(value, select, sources)
            {
                push_asks(column, KindTest::Pattern(call.function), pattern, found);
            }
        }
        PlanExpression::And(pair) | PlanExpression::Or(pair) => {
            walk_expression(&pair.left, select, sources, found);
            walk_expression(&pair.right, select, sources, found);
        }
        PlanExpression::Not(inner) => walk_expression(inner, select, sources, found),
        PlanExpression::Column(_)
        | PlanExpression::Literal(_)
        | PlanExpression::Number(_)
        | PlanExpression::List(_) => {}
    }
}
