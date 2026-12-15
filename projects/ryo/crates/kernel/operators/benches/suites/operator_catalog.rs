//! Catalog construction, name lookup and admitted output shapes.
use crate::test_operations::{calls, schema};
use instrumentation::Off;
use ryo_operators::{
    self as ops, OperatorBindings as _, OperatorCatalog as _, OperatorSelection as _,
};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_tree::{FileTreeFactory, FileTrees as _};
/// Construct the operation catalog.
pub(crate) fn catalog_new(bencher: divan::Bencher<'_, '_>, size: u32) {
    bencher.bench_local(|| {
        crate::fixtures::repeat(size, || {
            ops::OperatorCatalogService::new(
                ryo_operators::OperatorItems::all(),
                std::hint::black_box(Off),
            )
        });
    });
}
/// Read the catalog’s operator roster.
pub(crate) fn catalog_operators(bencher: divan::Bencher<'_, '_>, size: u32) {
    let catalog = ops::OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off);
    bencher.bench_local(|| crate::fixtures::repeat(size, || catalog.operators()));
}
/// Read the authored spelling of each operator.
pub(crate) fn catalog_word(bencher: divan::Bencher<'_, '_>, size: u32) {
    let catalog = ops::OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off);
    let words = catalog.operators();
    bencher.bench_local(|| {
        for (word, _) in words.iter().copied().cycle().zip(0..size) {
            let _answer = std::hint::black_box(catalog.word(std::hint::black_box(word)));
        }
    });
}
/// Look up operators by their authored spellings.
pub(crate) fn catalog_find(bencher: divan::Bencher<'_, '_>, size: u32) {
    let catalog = ops::OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off);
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
pub(crate) fn catalog_name(bencher: divan::Bencher<'_, '_>, size: u32) {
    let catalog = ops::OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off);
    let calls = calls();
    bencher.bench_local(|| {
        for (call, _) in calls.iter().cycle().zip(0..size) {
            let _answer = std::hint::black_box(catalog.name(std::hint::black_box(call)));
        }
    });
}
/// Read input ordinals in authored order.
pub(crate) fn catalog_inputs(bencher: divan::Bencher<'_, '_>, size: u32) {
    let catalog = ops::OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off);
    let calls = calls();
    bencher.bench_local(|| {
        for (call, _) in calls.iter().cycle().zip(0..size) {
            drop(std::hint::black_box(
                catalog.inputs(std::hint::black_box(call)),
            ));
        }
    });
}
/// Derive output fields for the full typed roster.
pub(crate) fn catalog_shape(bencher: divan::Bencher<'_, '_>, size: u32) {
    let catalog = ops::OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off);
    let schema = schema();
    let calls = calls();
    let joined = calls
        .iter()
        .map(|call| {
            let count = if matches!(call, ops::OperatorCall::Base(_)) {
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
        drop(crate::fixtures::checked(
            catalog.shape(call, shapes),
            "registered catalog shape",
        ));
    }
    bencher.bench_local(|| {
        for ((call, shapes), _) in joined.iter().cycle().zip(0..size) {
            drop(std::hint::black_box(crate::fixtures::checked(
                catalog.shape(std::hint::black_box(call), shapes),
                "validated catalog shape",
            )));
        }
    });
}

use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};

/// Resolve the output layout from the original projection's source names and selected ordinals.
pub(crate) struct CatalogReplay;
impl<I: Instruments> ReplayCase<I> for CatalogReplay {
    const OPERATION: OperationId = OperationId::new("catalog-project-shape");
    type Prepared = (
        ops::OperatorCatalogService<I>,
        ops::OperatorCall,
        Vec<ryo_table::Shape>,
    );
    type Expected = crate::fixtures::Oracle;
    type Output<'a>
        = Result<ryo_table::Shape, ops::OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = crate::fixtures::invocation(capture, true, <Self as ReplayCase<I>>::OPERATION)?;
        Ok(Preparation {
            prepared: (
                ops::OperatorCatalogService::new(ryo_operators::OperatorItems::all(), kit),
                data.call,
                data.shapes,
            ),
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
        crate::fixtures::verify_shape(expected, actual, checks);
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
fn prefix_call(kind: &str, text: Option<&str>) -> ops::OperatorCall {
    use crate::fixtures::{and_expr, cmp_expr, col_expr, select_item};
    let equal = |column: &str, value: &str| {
        cmp_expr(
            ops::Comparator::Equal,
            col_expr(ops::SourceAlias::Unwritten, column),
            ops::PlanExpression::Literal(ops::PlanConstant::Text(value.to_owned().into())),
        )
    };
    let kind_test = equal("kind", kind);
    let (columns, condition) = if let Some(spelling) = text {
        (
            ops::SelectedColumns::Items(
                vec![select_item(ops::SourceAlias::Unwritten, "id", "id")].into(),
            ),
            and_expr(kind_test, equal("text", spelling)),
        )
    } else {
        (ops::SelectedColumns::All, kind_test)
    };
    ops::OperatorCall::Select(ops::SelectArguments {
        sources: vec![ops::SelectSource {
            step: 0.into(),
            alias: ops::SourceAlias::Unwritten,
        }],
        columns,
        condition: ops::RowCondition::Tested(condition.into()),
        count: ops::CountMark::Unmarked,
        probe: ops::ProbeMark::Unmarked,
    })
}

/// Select identifiers on edges that do not carry the excluded field.
fn edge_call(exclude: &str) -> ops::OperatorCall {
    use crate::fixtures::{and_expr, cmp_expr, col_expr, select_item};
    let edge = ops::SourceAlias::Written("e".to_owned().into());
    let item = ops::SourceAlias::Written("i".to_owned().into());
    let condition = and_expr(
        cmp_expr(
            ops::Comparator::Equal,
            col_expr(edge.clone(), "child"),
            col_expr(item.clone(), "id"),
        ),
        cmp_expr(
            ops::Comparator::NotEqual,
            col_expr(edge.clone(), "field"),
            ops::PlanExpression::Literal(ops::PlanConstant::Text(exclude.to_owned().into())),
        ),
    );
    ops::OperatorCall::Select(ops::SelectArguments {
        sources: vec![
            ops::SelectSource {
                step: 0.into(),
                alias: edge.clone(),
            },
            ops::SelectSource {
                step: 1.into(),
                alias: item.clone(),
            },
        ],
        columns: ops::SelectedColumns::Items(
            vec![
                select_item(item, "id", "id"),
                select_item(edge, "field", "field"),
            ]
            .into(),
        ),
        condition: ops::RowCondition::Tested(condition.into()),
        count: ops::CountMark::Unmarked,
        probe: ops::ProbeMark::Unmarked,
    })
}

/// The first probe keeps matching edges. The second requires a later sibling.
fn sibling_calls(probe: &[String; 2]) -> [ops::OperatorCall; 2] {
    use crate::fixtures::{and_expr, cmp_expr, col_expr, select_item};
    use ops::Comparator::{Equal, Greater};
    let left = ops::SourceAlias::Written("l".to_owned().into());
    let right = ops::SourceAlias::Written("r".to_owned().into());
    let column = |name: &str| col_expr(left.clone(), name);
    let other = |name: &str| col_expr(right.clone(), name);
    let literal = |value: &str| {
        ops::PlanExpression::Literal(ops::PlanConstant::Text(value.to_owned().into()))
    };
    let select = |names: &[&str], condition: ops::PlanExpression| {
        ops::OperatorCall::Select(ops::SelectArguments {
            sources: vec![
                ops::SelectSource {
                    step: 0.into(),
                    alias: left.clone(),
                },
                ops::SelectSource {
                    step: 1.into(),
                    alias: right.clone(),
                },
            ],
            columns: ops::SelectedColumns::Items(
                names
                    .iter()
                    .map(|name| select_item(left.clone(), name, name))
                    .collect::<Vec<_>>()
                    .into(),
            ),
            condition: ops::RowCondition::Tested(condition.into()),
            count: ops::CountMark::Unmarked,
            probe: ops::ProbeMark::Probed(1.into()),
        })
    };
    let [kind, text] = probe;
    [
        select(
            &["parent", "child", "ordinal"],
            and_expr(
                and_expr(
                    cmp_expr(Equal, column("child"), other("id")),
                    cmp_expr(Equal, other("kind"), literal(kind)),
                ),
                cmp_expr(Equal, other("text"), literal(text)),
            ),
        ),
        select(
            &["parent", "child"],
            and_expr(
                cmp_expr(Equal, column("parent"), other("parent")),
                cmp_expr(Greater, other("ordinal"), column("ordinal")),
            ),
        ),
    ]
}

/// Recreate the captured graph in original node order.
pub(crate) fn prefix_steps<'a>(
    query: &SyntaxQuery,
    source: ops::PlanInput<'a>,
    edges: ops::PlanInput<'a>,
) -> Vec<(ops::OperatorCall, Vec<ops::PlanInput<'a>>)> {
    use ops::PlanInput::Node;
    let mut steps = vec![(ops::OperatorCall::Base(0.into()), vec![source])];
    match query {
        SyntaxQuery::Single { kind, text } => {
            steps.push((prefix_call(kind, Some(text)), vec![Node(0.into())]));
        }
        SyntaxQuery::Edge { child, exclude, .. } => {
            steps.push((ops::OperatorCall::Base(1.into()), vec![edges]));
            steps.push((prefix_call(child, None), vec![Node(0.into())]));
            steps.push((edge_call(exclude), vec![Node(1.into()), Node(2.into())]));
        }
        SyntaxQuery::Sibling { probe, .. } => {
            steps.push((ops::OperatorCall::Base(1.into()), vec![edges]));
            let [matching, later] = sibling_calls(probe);
            steps.push((matching, vec![Node(1.into()), Node(0.into())]));
            steps.push((later, vec![Node(2.into()), Node(1.into())]));
        }
        SyntaxQuery::Union { branches, .. } => {
            steps.push((ops::OperatorCall::Base(1.into()), vec![edges]));
            for (kind, filtered) in branches.iter().zip([2_u32, 4]) {
                steps.push((prefix_call(kind, None), vec![Node(0.into())]));
                steps.push((
                    ops::OperatorCall::Project(ops::ProjectArguments {
                        from: 0.into(),
                        columns: vec!["kind".to_owned().into()],
                    }),
                    vec![Node(filtered.into())],
                ));
            }
            steps.push((
                ops::OperatorCall::Union(ops::UnionArguments {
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
    pub(crate) fn grammar(
        &self,
    ) -> (
        ryo_symbols::intern::types::Dictionary,
        crate::tables::TestTable,
        crate::tables::TestTable,
    ) {
        let fixture_words = ryo_symbols::factory::new(Off);
        use crate::tables::TestTable;
        use ryo_symbols::intern::interface::InternServicePort as _;
        let mut dictionary = ryo_symbols::factory::new(Off)
            .layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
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
    pub(crate) fn tree(&self) -> ryo_tree::FileTree<Off> {
        use ryo_tree::TreeWrite as _;
        let mut tree = FileTreeFactory::new(Off).empty();
        {
            let mut writer = ryo_tree::tree_write::service::writer(&mut tree, 8.into());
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
            let _root = ryo_tree::tree_write::service::finished(&mut writer);
        }
        tree
    }
    /// Grammar codes with source-carried text.
    pub(crate) fn text_policy(&self) -> Vec<ops::TextCarriage> {
        if matches!(self.query, SyntaxQuery::Edge { .. }) {
            return vec![ops::TextCarriage::Omitted; self.kinds.len()];
        }
        self.kinds
            .iter()
            .map(|kind| match kind.as_str() {
                "ident" | "literal" => ops::TextCarriage::Carries,
                _ => ops::TextCarriage::Omitted,
            })
            .collect()
    }
}

/// Physical columns for element or edge relations.
pub(crate) fn prefix_shape(form: ops::TreeForm) -> ryo_table::Shape {
    use ryo_table::{CellKind, Shape, ShapeColumn};
    let columns = if matches!(form, ops::TreeForm::Elements) {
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
