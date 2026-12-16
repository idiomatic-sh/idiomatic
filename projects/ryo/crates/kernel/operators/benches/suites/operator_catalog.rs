//! Catalog construction, name lookup and admitted output shapes.
use crate::fixtures::Oracle;
use crate::tables::TestTable;
use crate::{fixtures, test_operations};
use divan::Bencher;
use instrumentation::{Instruments as _, Off};
use ops::compare::types::Comparator::{Equal, Greater};
use ops::prepare::types::PlanInput::Node;
use regex::bytes::Regex;
use ryo_operators as ops;
use ryo_operators::file_resources::interface::FileResourcesServicePort;
use ryo_operators::kernels::concepts::unary_binding::interface::{
    CaptureDictionary, OccurrenceSink,
};
use ryo_operators::operator_catalog::concepts::capture_dictionary::interface::CaptureDictionaryServicePort;
use ryo_operators::operator_catalog::concepts::capture_dictionary::types::{
    CaptureLookup, SlotOrdinal,
};
use ryo_operators::operator_catalog::concepts::capture_walk::types::{
    PathFragment, PatternFragment,
};
use ryo_operators::operator_catalog::concepts::occurrence_sink::interface::OccurrenceSinkServicePort;
use ryo_operators::operator_catalog::concepts::occurrence_sink::types::{
    OccurrenceRow, SourceInterval,
};
use ryo_operators::operator_catalog::concepts::operator_bindings;
use ryo_operators::operator_catalog::types::SourceMatchesArguments;
use ryo_operators::{
    compare::types::Comparator, compare::types::PlanConstant, compare::types::PlanExpression,
    compare::types::SourceAlias, operands::types::CountMark, operands::types::ProbeMark,
    operands::types::RowCondition, operands::types::SelectedColumns,
    operator_catalog::concepts::operator_bindings::interface::OperatorBindingsServicePort,
    operator_catalog::concepts::operator_selection::interface::OperatorSelectionServicePort as _,
    operator_catalog::errors::OperatorFault,
    operator_catalog::interface::OperatorCatalogServicePort, operator_catalog::types::OperatorCall,
    operator_catalog::types::ProjectArguments, operator_catalog::types::SelectArguments,
    operator_catalog::types::UnionArguments, prepare::types::PlanInput, prepare::types::TreeForm,
    run::types::TextCarriage,
};
use ryo_operators::{
    compare::types::PlanNumber,
    operands::types::{Direction, ExistsMark, ExtendedValue, SelectSource},
    operator_catalog::types::{AntijoinArguments, AxisArguments, ExtendArguments},
};
use ryo_replay::ComponentKit;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_tree::tree_read::interface::TreeReadServicePort;

/// Construct the operation catalog.
pub(crate) fn catalog_new(bencher: Bencher<'_, '_>, size: u32) {
    bencher.bench_local(|| {
        fixtures::repeat(size, || {
            ops::operator_catalog::factory::new(
                operator_bindings::factory::new(Off),
                std::hint::black_box(Off),
            )
        });
    });
}
/// Read the catalog’s operator roster.
pub(crate) fn catalog_operators(bencher: Bencher<'_, '_>, size: u32) {
    let catalog = ops::operator_catalog::factory::new(operator_bindings::factory::new(Off), Off);
    bencher.bench_local(|| fixtures::repeat(size, || catalog.operators()));
}
/// Read the authored spelling of each operator.
pub(crate) fn catalog_word(bencher: Bencher<'_, '_>, size: u32) {
    let catalog = ops::operator_catalog::factory::new(operator_bindings::factory::new(Off), Off);
    let words = catalog.operators();
    bencher.bench_local(|| {
        for (word, _) in words.iter().copied().cycle().zip(0..size) {
            let _answer = std::hint::black_box(catalog.word(std::hint::black_box(word)));
        }
    });
}
/// Look up operators by their authored spellings.
pub(crate) fn catalog_find(bencher: Bencher<'_, '_>, size: u32) {
    let catalog = ops::operator_catalog::factory::new(operator_bindings::factory::new(Off), Off);
    let words = catalog
        .operators()
        .iter()
        .map(|word| <&str>::from(catalog.word(*word)))
        .collect::<Vec<_>>();
    bencher.bench_local(|| {
        for (word, _) in words.iter().cycle().zip(0..size) {
            let _answer = std::hint::black_box(catalog.find(std::hint::black_box(*word).into()));
        }
    });
}
/// Resolve typed calls to operator names.
pub(crate) fn catalog_name(bencher: Bencher<'_, '_>, size: u32) {
    let catalog = ops::operator_catalog::factory::new(operator_bindings::factory::new(Off), Off);
    let calls = test_operations::calls();
    bencher.bench_local(|| {
        for (call, _) in calls.iter().cycle().zip(0..size) {
            let _answer = std::hint::black_box(catalog.name(std::hint::black_box(call)));
        }
    });
}
/// Read input ordinals in authored order.
pub(crate) fn catalog_inputs(bencher: Bencher<'_, '_>, size: u32) {
    let catalog = ops::operator_catalog::factory::new(operator_bindings::factory::new(Off), Off);
    let calls = test_operations::calls();
    bencher.bench_local(|| {
        for (call, _) in calls.iter().cycle().zip(0..size) {
            drop(std::hint::black_box(
                catalog.inputs(std::hint::black_box(call)),
            ));
        }
    });
}
/// Derive output fields for the full typed roster.
pub(crate) fn catalog_shape(bencher: Bencher<'_, '_>, size: u32) {
    let catalog = ops::operator_catalog::factory::new(operator_bindings::factory::new(Off), Off);
    let schema = test_operations::schema();
    let calls = test_operations::calls();
    let joined = calls
        .iter()
        .map(|call| {
            let count = if matches!(call, OperatorCall::Base(_)) {
                1
            } else {
                let sources = catalog.selected_operators().sources(call);
                assert_eq!(
                    sources.0,
                    catalog.inputs(call).0,
                    "selected operator and catalog must agree on input order"
                );
                sources.0.len()
            };
            (call, vec![&schema; count])
        })
        .collect::<Vec<_>>();
    for (call, shapes) in &joined {
        drop(fixtures::checked(
            catalog.shape(call, shapes),
            "registered catalog shape",
        ));
    }
    bencher.bench_local(|| {
        for ((call, shapes), _) in joined.iter().cycle().zip(0..size) {
            drop(std::hint::black_box(fixtures::checked(
                catalog.shape(std::hint::black_box(call), shapes),
                "validated catalog shape",
            )));
        }
    });
}

/// Resolve the output layout from the original projection's source names and selected ordinals.
pub(crate) struct CatalogReplay;
impl<C: OperatorCatalogServicePort + 'static> ReplayCase<RecordingKit, C> for CatalogReplay {
    const OPERATION: OperationId = OperationId::new("catalog-project-shape");
    type Prepared = (C, OperatorCall, Vec<Shape>);
    type Expected = Oracle;
    type Output<'a>
        = Result<Shape, OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: C,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = fixtures::invocation(
            capture,
            true,
            <Self as ReplayCase<RecordingKit, C>>::OPERATION,
        )?;
        Ok(Preparation {
            prepared: (kit, data.call, data.shapes),
            expected: data.oracle,
        })
    }
    fn run((catalog, call, shapes): &mut Self::Prepared) -> Self::Output<'_> {
        catalog.shape(call, &shapes.iter().collect::<Vec<_>>())
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        fixtures::verify_shape(expected, actual, checks);
    }
}

/// Replay schema binding directly, independently of catalog orchestration.
pub(crate) struct BindingsReplay;
impl<C: OperatorBindingsServicePort + 'static> ReplayCase<RecordingKit, C> for BindingsReplay {
    const OPERATION: OperationId = OperationId::new("bindings-project-shape");
    type Prepared = (C, OperatorCall, Vec<Shape>);
    type Expected = Oracle;
    type Output<'a>
        = Result<Shape, OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: C,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = fixtures::invocation(
            capture,
            true,
            <Self as ReplayCase<RecordingKit, C>>::OPERATION,
        )?;
        Ok(Preparation {
            prepared: (kit, data.call, data.shapes),
            expected: data.oracle,
        })
    }
    fn run((bindings, call, shapes): &mut Self::Prepared) -> Self::Output<'_> {
        bindings.shape_of(call, &shapes.iter().collect::<Vec<_>>())
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        fixtures::verify_shape(expected, actual, checks);
    }
}

/// Syntax tree, grammar and query captured together.
#[derive(serde::Deserialize)]
pub(crate) struct PrefixInput {
    /// Names indexed by grammar code.
    pub kinds: Vec<String>,
    /// Original file contents.
    pub source: String,
    /// Token kinds and half-open byte ranges.
    pub tokens: Vec<(u16, u32, u32)>,
    /// Which original syntax graph was captured.
    #[serde(flatten)]
    pub query: SyntaxQuery,
}

/// Predicates on a single tree or on two union branches.
#[derive(serde::Deserialize)]
#[serde(untagged)]
pub(crate) enum SyntaxQuery {
    /// Match all aliases of a kind and its token spelling.
    Single {
        /// Kind spelling.
        kind: String,
        /// Token spelling.
        text: String,
    },
    /// Keep syntax edges joining identifiers outside a named field.
    Edge {
        /// Syntax kind required on the child.
        child: String,
        /// Field spelling to exclude.
        exclude: String,
        /// Grammar fields in dictionary order.
        fields: [String; 5],
    },
    /// Match the first identifier only when another child follows it.
    Sibling {
        /// Kind and token text required on the first edge.
        probe: [String; 2],
        /// Grammar fields in dictionary order.
        fields: [String; 5],
    },
    /// Project a kind from each branch and combine distinct rows.
    Union {
        /// Kind spellings per branch.
        branches: [String; 2],
        /// Grammar fields in dictionary order.
        fields: [String; 5],
    },
}

/// Rebuild the captured syntax query using the original source and output columns.
fn prefix_call(kind: &str, text: Option<&str>) -> OperatorCall {
    let equal = |column: &str, value: &str| {
        fixtures::cmp_expr(
            Equal,
            fixtures::col_expr(SourceAlias::Unwritten, column),
            PlanExpression::Literal(PlanConstant::Text(value.to_owned().into())),
        )
    };
    let kind_test = equal("kind", kind);
    let (columns, condition) = if let Some(spelling) = text {
        (
            SelectedColumns::Items(
                vec![fixtures::select_item(SourceAlias::Unwritten, "id", "id")].into(),
            ),
            fixtures::and_expr(kind_test, equal("text", spelling)),
        )
    } else {
        (SelectedColumns::All, kind_test)
    };
    OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            step: 0.into(),
            alias: SourceAlias::Unwritten,
        }],
        columns,
        condition: RowCondition::Tested(condition.into()),
        count: CountMark::Unmarked,
        probe: ProbeMark::Unmarked,
    })
}

/// Select identifiers on edges that do not carry the excluded field.
fn edge_call(exclude: &str) -> OperatorCall {
    let edge = SourceAlias::Written("e".to_owned().into());
    let item = SourceAlias::Written("i".to_owned().into());
    let condition = fixtures::and_expr(
        fixtures::cmp_expr(
            Equal,
            fixtures::col_expr(edge.clone(), "child"),
            fixtures::col_expr(item.clone(), "id"),
        ),
        fixtures::cmp_expr(
            Comparator::NotEqual,
            fixtures::col_expr(edge.clone(), "field"),
            PlanExpression::Literal(PlanConstant::Text(exclude.to_owned().into())),
        ),
    );
    OperatorCall::Select(SelectArguments {
        sources: vec![
            SelectSource {
                step: 0.into(),
                alias: edge.clone(),
            },
            SelectSource {
                step: 1.into(),
                alias: item.clone(),
            },
        ],
        columns: SelectedColumns::Items(
            vec![
                fixtures::select_item(item, "id", "id"),
                fixtures::select_item(edge, "field", "field"),
            ]
            .into(),
        ),
        condition: RowCondition::Tested(condition.into()),
        count: CountMark::Unmarked,
        probe: ProbeMark::Unmarked,
    })
}

/// The first probe keeps matching edges. The second requires a later sibling.
fn sibling_calls(probe: &[String; 2]) -> [OperatorCall; 2] {
    let left = SourceAlias::Written("l".to_owned().into());
    let right = SourceAlias::Written("r".to_owned().into());
    let column = |name: &str| fixtures::col_expr(left.clone(), name);
    let other = |name: &str| fixtures::col_expr(right.clone(), name);
    let literal =
        |value: &str| PlanExpression::Literal(PlanConstant::Text(value.to_owned().into()));
    let select = |names: &[&str], condition: PlanExpression| {
        OperatorCall::Select(SelectArguments {
            sources: vec![
                SelectSource {
                    step: 0.into(),
                    alias: left.clone(),
                },
                SelectSource {
                    step: 1.into(),
                    alias: right.clone(),
                },
            ],
            columns: SelectedColumns::Items(
                names
                    .iter()
                    .map(|name| fixtures::select_item(left.clone(), name, name))
                    .collect::<Vec<_>>()
                    .into(),
            ),
            condition: RowCondition::Tested(condition.into()),
            count: CountMark::Unmarked,
            probe: ProbeMark::Probed(1.into()),
        })
    };
    let [kind, text] = probe;
    [
        select(
            &["parent", "child", "ordinal"],
            fixtures::and_expr(
                fixtures::and_expr(
                    fixtures::cmp_expr(Equal, column("child"), other("id")),
                    fixtures::cmp_expr(Equal, other("kind"), literal(kind)),
                ),
                fixtures::cmp_expr(Equal, other("text"), literal(text)),
            ),
        ),
        select(
            &["parent", "child"],
            fixtures::and_expr(
                fixtures::cmp_expr(Equal, column("parent"), other("parent")),
                fixtures::cmp_expr(Greater, other("ordinal"), column("ordinal")),
            ),
        ),
    ]
}

/// Recreate the captured graph in original node order.
pub(crate) fn prefix_steps<'a>(
    query: &SyntaxQuery,
    source: PlanInput<'a>,
    edges: PlanInput<'a>,
) -> Vec<(OperatorCall, Vec<PlanInput<'a>>)> {
    let mut steps = vec![(OperatorCall::Base(0.into()), vec![source])];
    match query {
        SyntaxQuery::Single { kind, text } => {
            steps.push((prefix_call(kind, Some(text)), vec![Node(0.into())]));
        }
        SyntaxQuery::Edge { child, exclude, .. } => {
            steps.push((OperatorCall::Base(1.into()), vec![edges]));
            steps.push((prefix_call(child, None), vec![Node(0.into())]));
            steps.push((edge_call(exclude), vec![Node(1.into()), Node(2.into())]));
        }
        SyntaxQuery::Sibling { probe, .. } => {
            steps.push((OperatorCall::Base(1.into()), vec![edges]));
            let [matching, later] = sibling_calls(probe);
            steps.push((matching, vec![Node(1.into()), Node(0.into())]));
            steps.push((later, vec![Node(2.into()), Node(1.into())]));
        }
        SyntaxQuery::Union { branches, .. } => {
            steps.push((OperatorCall::Base(1.into()), vec![edges]));
            for (kind, filtered) in branches.iter().zip([2_u32, 4]) {
                steps.push((prefix_call(kind, None), vec![Node(0.into())]));
                steps.push((
                    OperatorCall::Project(ProjectArguments {
                        from: 0.into(),
                        columns: vec!["kind".to_owned().into()],
                    }),
                    vec![Node(filtered.into())],
                ));
            }
            steps.push((
                OperatorCall::Union(UnionArguments {
                    left: 0.into(),
                    right: 1.into(),
                    extra: Vec::new(),
                }),
                vec![Node(3.into()), Node(5.into())],
            ));
        }
    }
    steps
}

impl PrefixInput {
    /// Restore grammar IDs and reserve the missing field spelling when the edge query needs it.
    pub(crate) fn grammar(&self) -> (Dictionary, TestTable, TestTable) {
        let fixture_words = ryo_symbols::factory::new(Off);
        let mut dictionary = fixture_words.layer(&FrozenDictionary::default());
        let mut intern = |name: &String| {
            u64::from(u32::from(
                fixture_words.intern(&mut dictionary, name.as_bytes().into()),
            ))
            .into()
        };
        let grammar_kinds = TestTable::vocabulary(self.kinds.iter().map(&mut intern));
        let grammar_fields = match &self.query {
            SyntaxQuery::Single { .. } => TestTable::vocabulary([]),
            SyntaxQuery::Union { fields, .. }
            | SyntaxQuery::Sibling { fields, .. }
            | SyntaxQuery::Edge { fields, .. } => TestTable::vocabulary(fields.iter().map(intern)),
        };
        if matches!(self.query, SyntaxQuery::Edge { .. }) {
            let _empty = fixture_words.intern(&mut dictionary, [].as_slice().into());
        }
        (dictionary, grammar_kinds, grammar_fields)
    }

    /// Rebuild the original root and optional nested call with its argument fields.
    pub(crate) fn populate(&self, tree: &mut impl TreeReadServicePort) {
        {
            let writer = tree.writer(8.into());
            match self.query {
                SyntaxQuery::Single { .. } => {
                    writer.enter_node(0.into(), 0.into(), 0.into());
                    for &(kind, start, end) in &self.tokens {
                        writer.token(kind.into(), 0.into(), start.into(), end.into());
                    }
                    writer.leave_node(4.into());
                }
                SyntaxQuery::Edge { .. } => {
                    writer.enter_node(1.into(), u16::MAX.into(), 0.into());
                    for (&(kind, start, end), field) in self.tokens.iter().zip([u16::MAX, 0]) {
                        writer.token(kind.into(), field.into(), start.into(), end.into());
                    }
                    writer.leave_node(2.into());
                }
                SyntaxQuery::Union { .. } | SyntaxQuery::Sibling { .. } => {
                    writer.enter_node(0.into(), u16::MAX.into(), 0.into());
                    writer.enter_node(2.into(), 0.into(), 0.into());
                    for (&(kind, start, end), field) in self.tokens.iter().zip([0_u16, 1]) {
                        writer.token(kind.into(), field.into(), start.into(), end.into());
                    }
                    writer.leave_node(7.into());
                    writer.leave_node(7.into());
                }
            }
            let _root = writer.finished();
        }
    }
    /// Grammar codes with source-carried text.
    pub(crate) fn text_policy(&self) -> Vec<TextCarriage> {
        if matches!(self.query, SyntaxQuery::Edge { .. }) {
            return vec![TextCarriage::Omitted; self.kinds.len()];
        }
        self.kinds
            .iter()
            .map(|kind| match kind.as_str() {
                "ident" | "literal" => TextCarriage::Carries,
                _ => TextCarriage::Omitted,
            })
            .collect()
    }
}

/// Physical columns for element or edge relations.
pub(crate) fn prefix_shape(form: TreeForm) -> Shape {
    let columns = if matches!(form, TreeForm::Elements) {
        [
            ("id", CellKind::Node),
            ("kind", CellKind::Symbol),
            ("text", CellKind::Symbol),
            ("file", CellKind::File),
            ("span", CellKind::Span),
        ]
    } else {
        [
            ("parent", CellKind::Node),
            ("child", CellKind::Node),
            ("ordinal", CellKind::Number),
            ("field", CellKind::Symbol),
            ("file", CellKind::File),
        ]
    };
    Shape::from(
        columns
            .map(|(name, kind)| ShapeColumn {
                name: name.to_owned().into(),
                kind,
            })
            .to_vec(),
    )
}

/// The captured edge is retained only if its child has a block parent.
fn require_parent() -> OperatorCall {
    let edge = SourceAlias::Written("e".to_owned().into());
    let axis = SourceAlias::Written("a".to_owned().into());
    let condition = fixtures::cmp_expr(
        Equal,
        fixtures::col_expr(edge.clone(), "id"),
        fixtures::col_expr(axis.clone(), "id"),
    );
    OperatorCall::Select(SelectArguments {
        sources: vec![
            SelectSource {
                step: 0.into(),
                alias: edge.clone(),
            },
            SelectSource {
                step: 1.into(),
                alias: axis,
            },
        ],
        columns: SelectedColumns::Items(
            vec![
                fixtures::select_item(edge.clone(), "id", "id"),
                fixtures::select_item(edge, "field", "field"),
            ]
            .into(),
        ),
        condition: RowCondition::Tested(condition.into()),
        count: CountMark::Unmarked,
        probe: ProbeMark::Probed(1.into()),
    })
}

/// Fixed output used to check that the unary stage retains numeric literals.
fn marker() -> ExtendArguments {
    ExtendArguments {
        from: 0.into(),
        values: vec![ExtendedValue {
            name: "marker".to_owned().into(),
            value: PlanConstant::Number(PlanNumber::Whole(7_i64.into())),
        }],
    }
}

/// The edge capture starts with elements, edges, identifiers and the filtered join.
/// Block and wrapper IDs cannot remove the surviving identifier.
pub(super) fn extend_edge(steps: &mut Vec<(OperatorCall, Vec<PlanInput<'_>>)>) {
    let node = |i: u32| Node(i.into());
    let anti = || {
        OperatorCall::Antijoin(AntijoinArguments {
            left: 0.into(),
            right: 1.into(),
            left_on: vec!["id".to_owned().into()],
            right_on: vec!["id".to_owned().into()],
        })
    };
    for kind in ["block", "wrapper"] {
        steps.push((prefix_call(kind, None), vec![node(0)]));
    }
    steps.push((
        OperatorCall::Axis(AxisArguments {
            from: 0.into(),
            relation: 1.into(),
            domain: 2.into(),
            direction: Direction::Parent,
            exists: ExistsMark::Unmarked,
        }),
        vec![node(2), node(1), node(4)],
    ));
    steps.push((
        OperatorCall::Select(SelectArguments {
            sources: vec![SelectSource {
                step: 0.into(),
                alias: SourceAlias::Unwritten,
            }],
            columns: SelectedColumns::All,
            condition: RowCondition::Every,
            count: CountMark::Unmarked,
            probe: ProbeMark::Unmarked,
        }),
        vec![node(3)],
    ));
    steps.push((OperatorCall::Extend(marker()), vec![node(7)]));
    steps.push((
        OperatorCall::Union(UnionArguments {
            left: 0.into(),
            right: 1.into(),
            extra: Vec::new(),
        }),
        vec![node(4), node(5)],
    ));
    steps.push((anti(), vec![node(8), node(4)]));
    steps.push((anti(), vec![node(10), node(9)]));
    steps.push((require_parent(), vec![node(11), node(6)]));
}

/// Record outcomes on the worker's component clock without starting another span.
#[derive(Clone)]
pub(super) struct ObservedCapture<P>(pub(super) P, pub(super) ComponentKit);
/// One actual dictionary lookup on a cache miss.
pub(crate) const GROUPS: &str =
    "ryo_operators::operator_catalog::collections::operators::capture::item::match_groups";
/// One actual scan of the input row's source interval.
pub(crate) const OCCURRENCES: &str =
    "ryo_operators::operator_catalog::collections::operators::source_matches::item::occurrences";
impl<D: CaptureDictionary> CaptureDictionary for ObservedCapture<D> {
    type Session<'a, F: FileResourcesServicePort + 'a>
        = ObservedCapture<D::Session<'a, F>>
    where
        Self: 'a;
}
impl<'a, D: CaptureDictionary, F: FileResourcesServicePort + 'a>
    From<(
        &'a ObservedCapture<D>,
        &'a mut F,
        PatternFragment<'a>,
        PathFragment<'a>,
        &'a [Option<SlotOrdinal>],
    )> for ObservedCapture<D::Session<'a, F>>
{
    fn from(
        (owner, file, pattern, separators, columns): (
            &'a ObservedCapture<D>,
            &'a mut F,
            PatternFragment<'a>,
            PathFragment<'a>,
            &'a [Option<SlotOrdinal>],
        ),
    ) -> Self {
        Self(
            D::Session::from((&owner.0, file, pattern, separators, columns)),
            owner.1.clone(),
        )
    }
}
impl<D: CaptureDictionaryServicePort> CaptureDictionaryServicePort for ObservedCapture<D> {
    type Traversal = D::Traversal;
    fn match_groups(
        &mut self,
        key: CellWord,
        kind: CellKind,
    ) -> Result<CaptureLookup, OperatorFault> {
        let result = self.0.match_groups(key, kind);
        let outcome = match &result {
            Ok(CaptureLookup::Examined(_)) => "Examined",
            Ok(CaptureLookup::Unavailable) => "Unavailable",
            Err(_) => "Refused",
        };
        self.1.outcome(GROUPS.into(), outcome.into());
        result
    }
}
impl<S: OccurrenceSink> OccurrenceSink for ObservedCapture<S> {
    type Session<'a, F: FileResourcesServicePort + 'a, E>
        = ObservedCapture<S::Session<'a, F, E>>
    where
        Self: 'a,
        E: FnMut(&[CellWord]) -> Result<(), OperatorFault>;
}
impl<
    'a,
    S: OccurrenceSink,
    F: FileResourcesServicePort + 'a,
    E: FnMut(&[CellWord]) -> Result<(), OperatorFault>,
> From<(&'a ObservedCapture<S>, &'a Regex, &'a mut F, E)>
    for ObservedCapture<S::Session<'a, F, E>>
{
    fn from((owner, regex, file, emit): (&'a ObservedCapture<S>, &'a Regex, &'a mut F, E)) -> Self {
        Self(
            S::Session::from((&owner.0, regex, file, emit)),
            owner.1.clone(),
        )
    }
}
impl<S: OccurrenceSinkServicePort> OccurrenceSinkServicePort for ObservedCapture<S> {
    fn occurrences(
        self,
        arguments: &SourceMatchesArguments,
        search: SourceInterval<'_>,
        row: OccurrenceRow<'_>,
    ) -> Result<(), OperatorFault> {
        let result = self.0.occurrences(arguments, search, row);
        let outcome = if result.is_ok() {
            "Completed"
        } else {
            "Refused"
        };
        self.1.outcome(OCCURRENCES.into(), outcome.into());
        result
    }
}
