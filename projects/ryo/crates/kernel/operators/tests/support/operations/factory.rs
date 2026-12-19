//! Typed query fixtures used by the public catalog probes.
use crate::run_factory;
use crate::run_factory::Work;
use crate::tables::Store;
use crate::tables::TestTable;
use instrumentation::{Instruments, Off};
use ops::operator_catalog::types::OperatorCall as Call;
use ryo_operators as ops;
use ryo_operators::operator_catalog::concepts::operator_bindings;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::{
    compare::types::LiteralText, compare::types::PlanConstant, operands::types::AsOfBound,
    operands::types::CaptureSeparator, operands::types::ConstantRow, operands::types::CountMark,
    operands::types::CountedRows, operands::types::Direction, operands::types::EdgeKeys,
    operands::types::ExistsMark, operands::types::OptionalColumn, operands::types::OutputColumn,
    operands::types::ProbeMark, operands::types::RowCondition, operands::types::SelectedColumns,
    operands::types::Side, operands::types::StepInputs, operator_catalog::errors::OperatorFault,
    operator_catalog::interface::OperatorCatalogServicePort as _,
    operator_catalog::types::AntijoinArguments, operator_catalog::types::AsOfArguments,
    operator_catalog::types::AxisArguments, operator_catalog::types::CaptureArguments,
    operator_catalog::types::CyclesArguments, operator_catalog::types::EdgeArguments,
    operator_catalog::types::ExtendArguments, operator_catalog::types::FitsRenderedArguments,
    operator_catalog::types::GroupCountArguments, operator_catalog::types::GroupDigestArguments,
    operator_catalog::types::GroupOrderArguments, operator_catalog::types::GroupOrdinalArguments,
    operator_catalog::types::OperatorCall, operator_catalog::types::OperatorName,
    operator_catalog::types::OrderArguments, operator_catalog::types::OrderedDfsArguments,
    operator_catalog::types::OrderedMatchArguments, operator_catalog::types::PrefixesArguments,
    operator_catalog::types::ProjectArguments, operator_catalog::types::RankArguments,
    operator_catalog::types::RenderSyntaxArguments, operator_catalog::types::ReplaceArguments,
    operator_catalog::types::RowsArguments, operator_catalog::types::SelectArguments,
    operator_catalog::types::SetArguments, operator_catalog::types::SourceMatchesArguments,
    operator_catalog::types::SpanBetweenArguments, operator_catalog::types::SpanBoundsArguments,
    operator_catalog::types::SubtreeClassArguments, operator_catalog::types::UnionArguments,
    operator_catalog::types::WordsArguments, operator_catalog::types::WorklistArguments,
    prepare::types::PlanInput,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ColumnName, ShapeColumn};
use ryo_tree::tree_read::interface::TreeReadServicePort;

/// A column in the registered worker input.
fn name(text: &str) -> ColumnName {
    text.to_owned().into()
}
/// A bound query text literal.
fn literal(text: &str) -> LiteralText {
    text.to_owned().into()
}

/// Both ordered binary operations emit the original node from each side.
fn paired_nodes() -> Vec<OutputColumn> {
    [("origin", Side::Left), ("peer", Side::Right)]
        .map(|(field, side)| OutputColumn {
            name: name(field),
            side,
            column: name("node"),
        })
        .to_vec()
}
/// Shape supplying typed operands for the complete registered operator workload.
pub(crate) fn schema() -> Shape {
    [
        ("node", CellKind::Node),
        ("parent", CellKind::Node),
        ("child", CellKind::Node),
        ("key", CellKind::Number),
        ("order", CellKind::Number),
        ("text", CellKind::Symbol),
        ("source", CellKind::Span),
        ("file", CellKind::File),
        ("state", CellKind::Number),
        ("id", CellKind::Node),
    ]
    .map(|(column, kind)| ShapeColumn {
        name: name(column),
        kind,
    })
    .into_iter()
    .collect::<Vec<_>>()
    .into()
}
/// Authored valid argument shapes for every executable variant, including internal base.
pub(crate) fn calls() -> Vec<OperatorCall> {
    antijoin_through_follow()
        .into_iter()
        .chain(groups_through_order())
        .chain(walks_through_rows())
        .chain(selection_through_worklist())
        .collect()
}

/// Authored operands from antijoin through follow.
fn antijoin_through_follow() -> [OperatorCall; 11] {
    [
        Call::Antijoin(AntijoinArguments {
            left: 0.into(),
            right: 1.into(),
            left_on: vec![name("key")],
            right_on: vec![name("key")],
        }),
        Call::AsOf(AsOfArguments {
            left: 0.into(),
            right: 1.into(),
            left_on: vec![name("file"), name("key")],
            right_on: vec![name("file"), name("key")],
            left_order: name("order"),
            right_order: name("order"),
            bound: AsOfBound::AtOrBefore,
            output: paired_nodes(),
        }),
        Call::Axis(AxisArguments {
            from: 0.into(),
            relation: 1.into(),
            direction: Direction::Child,
            domain: 2.into(),
            exists: ExistsMark::Unmarked,
        }),
        Call::Base(0.into()),
        Call::Capture(CaptureArguments {
            from: 0.into(),
            path: name("file"),
            pattern: literal("django/{part}"),
            captures: vec![name("part")],
            separator: CaptureSeparator::Unwritten,
        }),
        Call::Closure(EdgeArguments {
            edges: 0.into(),
            source: name("parent"),
            destination: name("child"),
            keys: EdgeKeys::Unwritten,
        }),
        Call::Cycles(CyclesArguments {
            edges: 0.into(),
            source: name("parent"),
            destination: name("child"),
        }),
        Call::Difference(SetArguments {
            left: 0.into(),
            right: 1.into(),
            written_inputs: StepInputs(vec![0.into(), 1.into()]),
        }),
        Call::Extend(ExtendArguments {
            from: 0.into(),
            values: vec![ops::operands::types::ExtendedValue {
                name: name("extra"),
                value: PlanConstant::Text(literal("tag")),
            }],
        }),
        Call::FitsRendered(FitsRenderedArguments {
            from: 0.into(),
            texts: vec![name("text")],
            literals: vec![literal(""), literal("")],
            span: name("source"),
            max_line: 80.into(),
            tab_width: 4.into(),
        }),
        Call::Follow(EdgeArguments {
            edges: 0.into(),
            source: name("parent"),
            destination: name("child"),
            keys: EdgeKeys::Unwritten,
        }),
    ]
}

/// Authored operands from groups through order.
fn groups_through_order() -> [OperatorCall; 7] {
    [
        Call::GroupCount(GroupCountArguments {
            from: 0.into(),
            keys: vec![name("key")],
            count: name("count"),
            distinct: CountedRows::Distinct(name("key")),
        }),
        Call::GroupDigest(GroupDigestArguments {
            from: 0.into(),
            keys: vec![name("key")],
            distinct: name("key"),
            digest: name("digest"),
            count: name("count"),
        }),
        Call::GroupMax(GroupOrderArguments {
            from: 0.into(),
            keys: vec![name("key")],
            order: name("order"),
        }),
        Call::GroupMin(GroupOrderArguments {
            from: 0.into(),
            keys: vec![name("key")],
            order: name("order"),
        }),
        Call::GroupOrdinal(GroupOrdinalArguments {
            from: 0.into(),
            keys: vec![name("key")],
            order: name("order"),
            output: name("output"),
        }),
        Call::Intersection(SetArguments {
            left: 0.into(),
            right: 1.into(),
            written_inputs: StepInputs(vec![0.into(), 1.into()]),
        }),
        Call::Order(OrderArguments {
            from: 0.into(),
            keys: vec![name("key")],
            by: vec![ops::operands::types::OrderComparison {
                column: name("order"),
                kind: ops::operands::types::OrderKind::Number,
                direction: ops::operands::types::SortDirection::Ascending,
            }],
            position: name("order"),
            rank: name("rank"),
            step: name("step"),
        }),
    ]
}

/// Authored operands from walks through rows.
fn walks_through_rows() -> [OperatorCall; 8] {
    [
        Call::OrderedDfs(OrderedDfsArguments {
            from: 0.into(),
            root: name("node"),
            edges: 1.into(),
            source: name("parent"),
            destination: name("child"),
            order: name("order"),
            edge: name("key"),
            keys: vec![name("key")],
            output: name("output"),
        }),
        Call::OrderedMatch(OrderedMatchArguments {
            left: 0.into(),
            right: 1.into(),
            left_on: vec![name("key")],
            right_on: vec![name("key")],
            left_order: name("order"),
            right_order: name("order"),
            output: paired_nodes(),
        }),
        Call::Prefixes(PrefixesArguments {
            from: 0.into(),
            text: name("text"),
            separator: literal("/"),
            output: name("output"),
        }),
        Call::Project(ProjectArguments {
            from: 0.into(),
            columns: vec![name("key"), name("node")],
        }),
        Call::Rank(RankArguments {
            from: 0.into(),
            column: name("text"),
            sets: PlanConstant::List(vec![PlanConstant::List(vec![PlanConstant::Text(literal(
                "django/ModelQuery",
            ))])]),
            output: name("output"),
        }),
        Call::RenderSyntax(RenderSyntaxArguments {
            from: 0.into(),
            node: name("node"),
            context: literal("expression"),
            output: name("output"),
        }),
        Call::Replace(ReplaceArguments {
            from: 0.into(),
            text: name("text"),
            pattern: literal("[a-z]+"),
            replacement: literal("_"),
            output: name("output"),
        }),
        Call::Rows(
            RowsArguments {
                rows: vec![ConstantRow {
                    cells: vec![literal("key")],
                }],
                columns: vec![name("name")],
            }
            .into(),
        ),
    ]
}

/// Authored operands from selection through worklist.
fn selection_through_worklist() -> [OperatorCall; 8] {
    [
        Call::Select(SelectArguments {
            sources: vec![ops::operands::types::SelectSource {
                step: 0.into(),
                alias: ops::compare::types::SourceAlias::Unwritten,
            }],
            columns: SelectedColumns::All,
            condition: RowCondition::Every,
            probe: ProbeMark::Unmarked,
            count: CountMark::Unmarked,
        }),
        Call::SourceMatches(SourceMatchesArguments {
            from: 0.into(),
            span: name("source"),
            base_line: OptionalColumn::Unwritten,
            pattern: literal("[a-z]+"),
            output: name("output"),
            line_output: OptionalColumn::Unwritten,
            capture: OptionalColumn::Unwritten,
            capture_output: OptionalColumn::Unwritten,
            capture_text_output: OptionalColumn::Unwritten,
            capture_line_output: OptionalColumn::Unwritten,
            capture_texts: vec![],
        }),
        Call::SpanBetween(SpanBetweenArguments {
            from: 0.into(),
            start: name("source"),
            end: name("source"),
            output: name("output"),
        }),
        Call::SpanBounds(SpanBoundsArguments {
            from: 0.into(),
            span: name("source"),
            start_output: name("start_output"),
            end_output: name("end_output"),
        }),
        Call::SubtreeClass(SubtreeClassArguments {
            from: 0.into(),
            relation: 1.into(),
            labels: 2.into(),
            leaves: 3.into(),
            label: vec![name("text")],
            leaf_label: vec![name("text")],
            step: vec![name("key")],
            output: name("output"),
            id: name("node"),
            parent: name("parent"),
            child: name("child"),
        }),
        Call::Union(UnionArguments {
            left: 0.into(),
            right: 1.into(),
            extra: Vec::new(),
        }),
        Call::Words(WordsArguments {
            from: 0.into(),
            text: name("text"),
            word: name("word"),
        }),
        Call::Worklist(WorklistArguments {
            from: 0.into(),
            edges: 1.into(),
            lattice: 2.into(),
            root: name("node"),
            state: name("state"),
            source: name("parent"),
            destination: name("child"),
            order: name("order"),
            before: name("state"),
            output: name("output"),
            after: name("state"),
            lower: name("key"),
            upper: name("order"),
            root_keys: vec![],
            edge_keys: vec![],
            written_inputs: StepInputs(vec![0.into(), 1.into(), 2.into()]),
        }),
    ]
}

/// A regular one-edge component per pair keeps the graph operation's denominator at input rows.
pub(crate) fn workload<I>(
    kind: OperatorName,
    size: u32,
    kit: I,
) -> Result<
    Work<impl TreeReadServicePort, impl InternServicePort, impl RunServicePort<Store>>,
    OperatorFault,
>
where
    I: Instruments,
{
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let catalog = ops::operator_catalog::factory::new(operator_bindings::factory::new(Off), Off);
    let mut call = calls()
        .into_iter()
        .find(|call| catalog.name(call) == kind)
        .ok_or(OperatorFault::NotRun)?;
    if let OperatorCall::Rows(_) = call {
        call = OperatorCall::Rows(
            RowsArguments {
                columns: vec!["text".to_owned().into()],
                rows: (0..size)
                    .map(|i| ConstantRow {
                        cells: vec![format!("entry-{i}").into()],
                    })
                    .collect(),
            }
            .into(),
        );
    }
    let mut dictionary = fixture_words.layer(&FrozenDictionary::default());
    let word = u64::from(u32::from(
        fixture_words.intern(&mut dictionary, b"django/ModelQuery".as_slice().into()),
    ));
    let schema = schema();
    let aliases = catalog.inputs(&call);
    let count = if matches!(kind, OperatorName::Base) {
        1
    } else {
        aliases.0.len()
    };
    let rows = (0..size)
        .map(|i| {
            let i = u64::from(i);
            let base = i - i % 2;
            [i, base, base + 1, i / 2, i, word, 7, i % 2, 0, i]
        })
        .collect::<Vec<_>>();
    let data = TestTable::from_rows(
        &schema,
        &rows.iter().map(<[u64; 10]>::as_slice).collect::<Vec<_>>(),
    );
    let mut tables = vec![data; count];
    if kind == OperatorName::Worklist {
        *tables.get_mut(2).ok_or(OperatorFault::MissingInput)? =
            TestTable::from_rows(&schema, &[&[0, 0, 0, 0, 0, word, 7, 0, 0, 0]]);
    }
    let schemas = vec![schema; count];
    let count = u32::try_from(count).map_err(|_too_large| OperatorFault::MissingInput)?;
    let sources = (0..count)
        .map(|index| PlanInput::Relation(index.into()))
        .collect::<Vec<_>>();
    run_factory::using_dictionary(
        run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[(&call, &sources)],
        &schemas,
        tables,
        kit,
        dictionary,
    )
}
