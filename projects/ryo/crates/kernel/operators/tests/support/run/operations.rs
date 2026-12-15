//! Typed query fixtures used by the public catalog probes.
use crate::{builder, tables::TestTable};
use ryo_operators::{self as ops, OperatorCatalog as _};
use ryo_table::table::{
    schema::Shape,
    types::{CellKind, ColumnName, ShapeColumn},
};
/// A column in the registered worker input.
fn name(text: &str) -> ColumnName {
    text.to_owned().into()
}
/// A bound query text literal.
fn literal(text: &str) -> ops::LiteralText {
    text.to_owned().into()
}

/// Both ordered binary operations emit the original node from each side.
fn paired_nodes() -> Vec<ops::OutputColumn> {
    [("origin", ops::Side::Left), ("peer", ops::Side::Right)]
        .map(|(field, side)| ops::OutputColumn {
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
pub(crate) fn calls() -> Vec<ops::OperatorCall> {
    antijoin_through_follow()
        .into_iter()
        .chain(groups_through_order())
        .chain(walks_through_rows())
        .chain(selection_through_worklist())
        .collect()
}

/// Authored operands from antijoin through follow.
fn antijoin_through_follow() -> [ops::OperatorCall; 11] {
    use ops::OperatorCall as Call;
    [
        Call::Antijoin(ops::AntijoinArguments {
            left: 0.into(),
            right: 1.into(),
            left_on: vec![name("key")],
            right_on: vec![name("key")],
        }),
        Call::AsOf(ops::AsOfArguments {
            left: 0.into(),
            right: 1.into(),
            left_on: vec![name("file"), name("key")],
            right_on: vec![name("file"), name("key")],
            left_order: name("order"),
            right_order: name("order"),
            bound: ops::AsOfBound::AtOrBefore,
            output: paired_nodes(),
        }),
        Call::Axis(ops::AxisArguments {
            from: 0.into(),
            relation: 1.into(),
            direction: ops::Direction::Child,
            domain: 2.into(),
            exists: ops::ExistsMark::Unmarked,
        }),
        Call::Base(0.into()),
        Call::Capture(ops::CaptureArguments {
            from: 0.into(),
            path: name("file"),
            pattern: literal("django/{part}"),
            captures: vec![name("part")],
            separator: ops::CaptureSeparator::Unwritten,
        }),
        Call::Closure(ops::EdgeArguments {
            edges: 0.into(),
            source: name("parent"),
            destination: name("child"),
            keys: ops::EdgeKeys::Unwritten,
        }),
        Call::Cycles(ops::CyclesArguments {
            edges: 0.into(),
            source: name("parent"),
            destination: name("child"),
        }),
        Call::Difference(ops::SetArguments {
            left: 0.into(),
            right: 1.into(),
            written_inputs: ops::StepInputs(vec![0.into(), 1.into()]),
        }),
        Call::Extend(ops::ExtendArguments {
            from: 0.into(),
            values: vec![ops::ExtendedValue {
                name: name("extra"),
                value: ops::PlanConstant::Text(literal("tag")),
            }],
        }),
        Call::FitsRendered(ops::FitsRenderedArguments {
            from: 0.into(),
            texts: vec![name("text")],
            literals: vec![literal(""), literal("")],
            span: name("source"),
            max_line: 80.into(),
            tab_width: 4.into(),
        }),
        Call::Follow(ops::EdgeArguments {
            edges: 0.into(),
            source: name("parent"),
            destination: name("child"),
            keys: ops::EdgeKeys::Unwritten,
        }),
    ]
}

/// Authored operands from groups through order.
fn groups_through_order() -> [ops::OperatorCall; 7] {
    use ops::OperatorCall as Call;
    [
        Call::GroupCount(ops::GroupCountArguments {
            from: 0.into(),
            keys: vec![name("key")],
            count: name("count"),
            distinct: ops::CountedRows::Distinct(name("key")),
        }),
        Call::GroupDigest(ops::GroupDigestArguments {
            from: 0.into(),
            keys: vec![name("key")],
            distinct: name("key"),
            digest: name("digest"),
            count: name("count"),
        }),
        Call::GroupMax(ops::GroupOrderArguments {
            from: 0.into(),
            keys: vec![name("key")],
            order: name("order"),
        }),
        Call::GroupMin(ops::GroupOrderArguments {
            from: 0.into(),
            keys: vec![name("key")],
            order: name("order"),
        }),
        Call::GroupOrdinal(ops::GroupOrdinalArguments {
            from: 0.into(),
            keys: vec![name("key")],
            order: name("order"),
            output: name("output"),
        }),
        Call::Intersection(ops::SetArguments {
            left: 0.into(),
            right: 1.into(),
            written_inputs: ops::StepInputs(vec![0.into(), 1.into()]),
        }),
        Call::Order(ops::OrderArguments {
            from: 0.into(),
            keys: vec![name("key")],
            by: vec![ops::OrderComparison {
                column: name("order"),
                kind: ops::OrderKind::Number,
                direction: ops::SortDirection::Ascending,
            }],
            position: name("order"),
            rank: name("rank"),
            step: name("step"),
        }),
    ]
}

/// Authored operands from walks through rows.
fn walks_through_rows() -> [ops::OperatorCall; 8] {
    use ops::OperatorCall as Call;
    [
        Call::OrderedDfs(ops::OrderedDfsArguments {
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
        Call::OrderedMatch(ops::OrderedMatchArguments {
            left: 0.into(),
            right: 1.into(),
            left_on: vec![name("key")],
            right_on: vec![name("key")],
            left_order: name("order"),
            right_order: name("order"),
            output: paired_nodes(),
        }),
        Call::Prefixes(ops::PrefixesArguments {
            from: 0.into(),
            text: name("text"),
            separator: literal("/"),
            output: name("output"),
        }),
        Call::Project(ops::ProjectArguments {
            from: 0.into(),
            columns: vec![name("key"), name("node")],
        }),
        Call::Rank(ops::RankArguments {
            from: 0.into(),
            column: name("text"),
            sets: ops::PlanConstant::List(vec![ops::PlanConstant::List(vec![
                ops::PlanConstant::Text(literal("django/ModelQuery")),
            ])]),
            output: name("output"),
        }),
        Call::RenderSyntax(ops::RenderSyntaxArguments {
            from: 0.into(),
            node: name("node"),
            context: literal("expression"),
            output: name("output"),
        }),
        Call::Replace(ops::ReplaceArguments {
            from: 0.into(),
            text: name("text"),
            pattern: literal("[a-z]+"),
            replacement: literal("_"),
            output: name("output"),
        }),
        Call::Rows(
            ops::RowsArguments {
                rows: vec![ops::ConstantRow {
                    cells: vec![literal("key")],
                }],
                columns: vec![name("name")],
            }
            .into(),
        ),
    ]
}

/// Authored operands from selection through worklist.
fn selection_through_worklist() -> [ops::OperatorCall; 8] {
    use ops::OperatorCall as Call;
    [
        Call::Select(ops::SelectArguments {
            sources: vec![ops::SelectSource {
                step: 0.into(),
                alias: ops::SourceAlias::Unwritten,
            }],
            columns: ops::SelectedColumns::All,
            condition: ops::RowCondition::Every,
            probe: ops::ProbeMark::Unmarked,
            count: ops::CountMark::Unmarked,
        }),
        Call::SourceMatches(ops::SourceMatchesArguments {
            from: 0.into(),
            span: name("source"),
            base_line: ops::OptionalColumn::Unwritten,
            pattern: literal("[a-z]+"),
            output: name("output"),
            line_output: ops::OptionalColumn::Unwritten,
            capture: ops::OptionalColumn::Unwritten,
            capture_output: ops::OptionalColumn::Unwritten,
            capture_text_output: ops::OptionalColumn::Unwritten,
            capture_line_output: ops::OptionalColumn::Unwritten,
            capture_texts: vec![],
        }),
        Call::SpanBetween(ops::SpanBetweenArguments {
            from: 0.into(),
            start: name("source"),
            end: name("source"),
            output: name("output"),
        }),
        Call::SpanBounds(ops::SpanBoundsArguments {
            from: 0.into(),
            span: name("source"),
            start_output: name("start_output"),
            end_output: name("end_output"),
        }),
        Call::SubtreeClass(ops::SubtreeClassArguments {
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
        Call::Union(ops::UnionArguments {
            left: 0.into(),
            right: 1.into(),
            extra: Vec::new(),
        }),
        Call::Words(ops::WordsArguments {
            from: 0.into(),
            text: name("text"),
            word: name("word"),
        }),
        Call::Worklist(ops::WorklistArguments {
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
            written_inputs: ops::StepInputs(vec![0.into(), 1.into(), 2.into()]),
        }),
    ]
}

/// A regular one-edge component per pair keeps the graph operation's denominator at input rows.
pub(crate) fn workload<I>(
    kind: ops::OperatorName,
    size: u32,
    kit: I,
) -> Result<
    builder::Work<
        I,
        impl ryo_tree::tree_read::interface::TreeReadServicePort,
        impl ryo_symbols::intern::interface::InternServicePort,
        impl ryo_operators::prefix::interface::PrefixServicePort,
    >,
    ops::OperatorFault,
>
where
    I: instrumentation::Instruments,
{
    use ryo_symbols::intern::interface::InternServicePort as _;

    let fixture_words = ryo_symbols::factory::new(instrumentation::Off);
    let catalog =
        ops::OperatorCatalogService::new(ryo_operators::OperatorItems::all(), instrumentation::Off);
    let mut call = calls()
        .into_iter()
        .find(|call| catalog.name(call) == kind)
        .ok_or(ops::OperatorFault::NotRun)?;
    if let ops::OperatorCall::Rows(_) = call {
        call = ops::OperatorCall::Rows(
            ops::RowsArguments {
                columns: vec!["text".to_owned().into()],
                rows: (0..size)
                    .map(|i| ops::ConstantRow {
                        cells: vec![format!("entry-{i}").into()],
                    })
                    .collect(),
            }
            .into(),
        );
    }
    let mut dictionary =
        fixture_words.layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
    let word = u64::from(u32::from(
        fixture_words.intern(&mut dictionary, b"django/ModelQuery".as_slice().into()),
    ));
    let schema = schema();
    let aliases = catalog.inputs(&call);
    let count = if matches!(kind, ops::OperatorName::Base) {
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
    if kind == ops::OperatorName::Worklist {
        *tables.get_mut(2).ok_or(ops::OperatorFault::MissingInput)? =
            TestTable::from_rows(&schema, &[&[0, 0, 0, 0, 0, word, 7, 0, 0, 0]]);
    }
    let schemas = vec![schema; count];
    let count = u32::try_from(count).map_err(|_too_large| ops::OperatorFault::MissingInput)?;
    let sources = (0..count)
        .map(|index| ops::PlanInput::Relation(index.into()))
        .collect::<Vec<_>>();
    builder::using_dictionary(
        builder::empty_tree(),
        ryo_symbols::factory::new(instrumentation::Off),
        &[(&call, &sources)],
        &schemas,
        tables,
        kit,
        dictionary,
    )
}
