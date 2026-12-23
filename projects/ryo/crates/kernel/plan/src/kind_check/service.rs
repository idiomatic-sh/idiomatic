//! Syntax kind vocabulary checking over lowered steps.
use crate::expansion::types::PlanRelation;
use crate::expansion::types::RelationSource;
use crate::kind_check::constants::{FIELD_COLUMN, KIND_COLUMN};
use crate::kind_check::interface::KindCheckServicePort;
use crate::kind_check::types::{
    AskedKind, KindTest, KindVerdict, VocabularyColumn, VocabularyProvenance,
};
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
use ryo_operators::operands::types::{EdgeKeys, OutputColumn, RowCondition, SelectedColumns, Side};
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::steps::types::{RelationInput, StepNumber};
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::catalog::types::TreeReading;
use ryo_relations::description::types::KindVocabularies;
use ryo_relations::description::types::{FieldWord, KindWord};
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_table::table::types::ColumnName;

/// A catalog source that exposes a provider vocabulary.
struct VocabularySource<'a> {
    /// Written alias in this select.
    alias: &'a SourceAlias,
    /// Projected name at the current step.
    name: QueryView<'a>,
    /// Vocabulary exposed by the source.
    column: VocabularyProvenance,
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

    /// Only catalog tree readings introduce provider vocabulary.
    fn base_columns<'a>(&self, base: RelationInput, relations: &'a [PlanRelation]) -> Columns<'a> {
        let index = usize::try_from(u32::from(base)).unwrap_or(usize::MAX);
        let Some(relation) = relations.get(index) else {
            return Vec::new();
        };
        let reading = match relation.source {
            RelationSource::Catalog(id) => Some(self.catalog.tree_reading(id)),
            RelationSource::Declared
            | RelationSource::Hosted(_)
            | RelationSource::Observation(_) => None,
        };
        relation
            .shape
            .as_ref()
            .iter()
            .map(|item| {
                let name = item.name.as_ref();
                let column = match (reading, name) {
                    (Some(TreeReading::Nodes), KIND_COLUMN) => {
                        VocabularyProvenance::Vocabulary(VocabularyColumn::Kind)
                    }
                    (Some(TreeReading::Edges), FIELD_COLUMN) => {
                        VocabularyProvenance::Vocabulary(VocabularyColumn::Field)
                    }
                    _ => VocabularyProvenance::Unrestricted,
                };
                NamedColumn {
                    name: name.into(),
                    column,
                }
            })
            .collect()
    }

    /// Collect all kind-column words compared by `steps` in written walk order.
    fn asked_kinds(&self, steps: &[OperatorCall], relations: &[PlanRelation]) -> Vec<AskedKind> {
        let mut found = Vec::new();
        let mut outputs: Vec<Columns<'_>> = Vec::with_capacity(steps.len());
        for step in steps {
            let mut columns = Vec::new();
            match step {
                OperatorCall::Base(base) => columns = self.base_columns(*base, relations),
                OperatorCall::Select(select) => {
                    columns = selected(select, &outputs, &mut found);
                }
                OperatorCall::Rows(_) => {}
                OperatorCall::Union(args) => {
                    columns.extend(input(&outputs, args.left));
                    for source in std::iter::once(&args.right).chain(&args.extra) {
                        for entry in &mut columns {
                            if !input(&outputs, *source).any(|other| other == *entry) {
                                entry.column = VocabularyProvenance::Unrestricted;
                            }
                        }
                    }
                }
                OperatorCall::AsOf(args) => {
                    columns = joined(&outputs, args.left, args.right, &args.output);
                }
                OperatorCall::OrderedMatch(args) => {
                    columns = joined(&outputs, args.left, args.right, &args.output);
                }
                OperatorCall::GroupCount(args) => {
                    columns = project(&outputs, args.from, &args.keys);
                }
                OperatorCall::GroupDigest(args) => {
                    columns = project(&outputs, args.from, &args.keys);
                }
                OperatorCall::Project(args) => {
                    columns = project(&outputs, args.from, &args.columns);
                }
                OperatorCall::Closure(args) | OperatorCall::Follow(args) => {
                    if let EdgeKeys::Written(keys) = &args.keys {
                        columns = project(&outputs, args.edges, keys);
                    }
                    columns.extend(project(
                        &outputs,
                        args.edges,
                        [&args.source, &args.destination],
                    ));
                }
                OperatorCall::Cycles(args) => {
                    columns = project(&outputs, args.edges, [&args.source, &args.destination]);
                }
                OperatorCall::OrderedDfs(args) => {
                    columns = project(&outputs, args.from, args.keys.iter().chain([&args.root]));
                    columns.extend(project(
                        &outputs,
                        args.edges,
                        [&args.source, &args.destination, &args.edge],
                    ));
                }
                OperatorCall::Worklist(args) => {
                    columns = project(
                        &outputs,
                        args.from,
                        args.root_keys.iter().chain([&args.root]),
                    );
                    columns.extend(project(
                        &outputs,
                        args.edges,
                        [&args.source, &args.destination, &args.before],
                    ));
                }
                OperatorCall::Antijoin(args) => columns.extend(input(&outputs, args.left)),
                OperatorCall::Difference(args) | OperatorCall::Intersection(args) => {
                    columns.extend(input(&outputs, args.left));
                }
                OperatorCall::GroupMin(args) | OperatorCall::GroupMax(args) => {
                    columns.extend(input(&outputs, args.from));
                }
                OperatorCall::Axis(args) => columns.extend(input(&outputs, args.from)),
                OperatorCall::Capture(args) => columns.extend(input(&outputs, args.from)),
                OperatorCall::Extend(args) => columns.extend(input(&outputs, args.from)),
                OperatorCall::FitsRendered(args) => columns.extend(input(&outputs, args.from)),
                OperatorCall::GroupOrdinal(args) => columns.extend(input(&outputs, args.from)),
                OperatorCall::Order(args) => columns.extend(input(&outputs, args.from)),
                OperatorCall::Prefixes(args) => columns.extend(input(&outputs, args.from)),
                OperatorCall::Rank(args) => columns.extend(input(&outputs, args.from)),
                OperatorCall::RenderSyntax(args) => columns.extend(input(&outputs, args.from)),
                OperatorCall::Replace(args) => columns.extend(input(&outputs, args.from)),
                OperatorCall::SourceMatches(args) => columns.extend(input(&outputs, args.from)),
                OperatorCall::SpanBetween(args) => columns.extend(input(&outputs, args.from)),
                OperatorCall::SpanBounds(args) => columns.extend(input(&outputs, args.from)),
                OperatorCall::SubtreeClass(args) => columns.extend(input(&outputs, args.from)),
                OperatorCall::Words(args) => columns.extend(input(&outputs, args.from)),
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

/// Provenance retained by a projected column.
#[derive(Clone, Copy, PartialEq, Eq)]
struct NamedColumn<'a> {
    /// Name visible to the next operator.
    name: QueryView<'a>,
    /// Source vocabulary of the values.
    column: VocabularyProvenance,
}

/// Vocabulary-bearing names in a step's output.
type Columns<'a> = Vec<NamedColumn<'a>>;

/// Borrow vocabulary entries produced by the referenced step.
fn input<'a, 'b>(
    outputs: &'b [Columns<'a>],
    step: StepNumber,
) -> impl Iterator<Item = NamedColumn<'a>> + 'b {
    outputs
        .get(usize::from(step))
        .into_iter()
        .flatten()
        .copied()
}

/// Walk the condition before replacing the source names with projected aliases.
fn selected<'a>(
    select: &'a SelectArguments,
    outputs: &[Columns<'a>],
    found: &mut Vec<AskedKind>,
) -> Columns<'a> {
    let mut columns = Vec::new();
    let mut sources = Vec::new();
    for source in &select.sources {
        sources.extend(
            input(outputs, source.step).map(|NamedColumn { name, column }| VocabularySource {
                alias: &source.alias,
                name,
                column,
            }),
        );
    }
    if let RowCondition::Tested(condition) = &select.condition {
        walk_expression(condition.as_ref(), select, &sources, found);
    }
    match &select.columns {
        SelectedColumns::All => {
            columns.extend(sources.iter().map(|source| NamedColumn {
                name: source.name,
                column: source.column,
            }));
        }
        SelectedColumns::Items(items) => {
            for item in items.as_ref() {
                let column = vocabulary_column(&item.value, select, &sources);
                columns.push(NamedColumn {
                    name: item.name.as_ref().into(),
                    column,
                });
            }
        }
    }
    columns
}

/// Only retained names carry a vocabulary across a projection or aggregation.
fn project<'a>(
    outputs: &[Columns<'a>],
    step: StepNumber,
    names: impl IntoIterator<Item = &'a ColumnName>,
) -> Columns<'a> {
    let mut result = Vec::new();
    for name in names {
        result
            .extend(input(outputs, step).filter(|entry| <&str>::from(entry.name) == name.as_ref()));
    }
    result
}

/// Ordered joins write explicit aliases from either side.
fn joined<'a>(
    outputs: &[Columns<'a>],
    left: StepNumber,
    right: StepNumber,
    names: &'a [OutputColumn],
) -> Columns<'a> {
    let mut result = Vec::new();
    for output in names {
        let source = match output.side {
            Side::Left => left,
            Side::Right => right,
        };
        for NamedColumn { name, column } in input(outputs, source) {
            if <&str>::from(name) == output.column.as_ref() {
                result.push(NamedColumn {
                    name: output.name.as_ref().into(),
                    column,
                });
            }
        }
    }
    result
}

/// Resolve a column only on a catalog node or edge source.
fn vocabulary_column(
    expr: &PlanExpression,
    select: &SelectArguments,
    sources: &[VocabularySource<'_>],
) -> VocabularyProvenance {
    let PlanExpression::Column(read) = expr else {
        return VocabularyProvenance::Unrestricted;
    };
    let Some(source) = sources.iter().find(|source| {
        <&str>::from(source.name) == read.column.as_ref()
            && match &read.alias {
                SourceAlias::Written(_) => {
                    source.alias == &read.alias
                        || (select.sources.len() == 1
                            && matches!(source.alias, SourceAlias::Unwritten))
                }
                SourceAlias::Unwritten => true,
            }
    }) else {
        return VocabularyProvenance::Unrestricted;
    };
    source.column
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
                (VocabularyProvenance::Vocabulary(column), _) => {
                    push_asks(column, KindTest::Exact, &comparison.right, found);
                }
                (VocabularyProvenance::Unrestricted, VocabularyProvenance::Vocabulary(column)) => {
                    push_asks(column, KindTest::Exact, &comparison.left, found);
                }
                (VocabularyProvenance::Unrestricted, VocabularyProvenance::Unrestricted) => {}
            }
        }
        PlanExpression::In(pair) | PlanExpression::NotIn(pair) => {
            if let VocabularyProvenance::Vocabulary(column) =
                vocabulary_column(&pair.left, select, sources)
            {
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
                && let VocabularyProvenance::Vocabulary(column) =
                    vocabulary_column(value, select, sources)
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
