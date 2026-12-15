//! Build the original whole-node streams and read their actual worker results.
#![cfg(test)]
use crate::test_tables::TestTable;
use crate::test_worker::{self, Work};
use crate::{
    Comparator, ExpressionColumn, ExtendedValue, OperatorCall, OperatorFault, PlanConstant,
    PlanExpression, PlanInput, RowComparison, RowCondition, SourceAlias,
};
use instrumentation::Instruments;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_table::table::{
    schema::Shape,
    types::{CellKind, ShapeColumn},
};

/// The first relation and a dependency on a prior node in the restored graph.
pub(crate) fn relation() -> PlanInput<'static> {
    PlanInput::Relation(0.into())
}
pub(crate) fn node(ordinal: u32) -> PlanInput<'static> {
    PlanInput::Node(ordinal.into())
}

/// Original Defines rows have node, three copies of the name, node, file and span.
pub(crate) fn file<'a, Tree, I, Words, Rows>(
    file_tree: Tree,
    fixture_words: Words,
    calls: &[(OperatorCall, Vec<PlanInput<'static>>)],
    vocabulary: &[&str],
    rows: Rows,
    kit: I,
) -> Result<
    Work<
        I,
        Tree,
        Words,
        impl ryo_operators::prefix::interface::PrefixServicePort + use<Tree, I, Words, Rows>,
    >,
    OperatorFault,
>
where
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
    Rows: IntoIterator<Item = (&'a str, u64)>,
    I: Instruments,
    Words: ryo_symbols::intern::interface::InternServicePort,
{
    let (physical, dictionary) = definitions(&fixture_words, vocabulary, rows);
    with_definitions(file_tree, fixture_words, calls, &physical, kit, dictionary)
}

/// Encode rows while the caller's vocabulary is borrowed.
pub(crate) fn definitions<'a>(
    fixture_words: &impl ryo_symbols::intern::interface::InternServicePort,
    vocabulary: &[&str],
    rows: impl IntoIterator<Item = (&'a str, u64)>,
) -> (Vec<[u64; 7]>, ryo_symbols::intern::types::Dictionary) {
    let mut dictionary = ryo_symbols::factory::new(instrumentation::Off)
        .layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
    for word in vocabulary {
        let _id = fixture_words.intern(&mut dictionary, word.as_bytes().into());
    }
    let physical = rows
        .into_iter()
        .enumerate()
        .map(|(i, (text, span))| {
            let at = u64::try_from(i).unwrap();
            let id = u64::from(u32::from(
                fixture_words.intern(&mut dictionary, text.as_bytes().into()),
            ));
            [at, id, id, id, at, 0, span]
        })
        .collect::<Vec<_>>();
    (physical, dictionary)
}

pub(crate) fn with_definitions<Tree, I, Words>(
    file_tree: Tree,
    dictionaries: Words,
    calls: &[(OperatorCall, Vec<PlanInput<'static>>)],
    physical: &[[u64; 7]],
    kit: I,
    dictionary: ryo_symbols::intern::types::Dictionary,
) -> Result<
    Work<
        I,
        Tree,
        Words,
        impl ryo_operators::prefix::interface::PrefixServicePort + use<Tree, I, Words>,
    >,
    OperatorFault,
>
where
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
    I: Instruments,
    Words: ryo_symbols::intern::interface::InternServicePort,
{
    let shape = defines_shape();
    let table = TestTable::from_rows(
        &shape,
        &physical.iter().map(<[_; 7]>::as_slice).collect::<Vec<_>>(),
    );
    let steps = calls
        .iter()
        .map(|(call, inputs)| (call, inputs.as_slice()))
        .collect::<Vec<_>>();
    test_worker::using_dictionary(
        file_tree,
        dictionaries,
        &steps,
        &[shape],
        vec![table],
        kit,
        dictionary,
    )
}

/// Declared layout of each original Defines row.
pub(crate) fn defines_shape() -> Shape {
    Shape::from(
        [
            ("node", CellKind::Node),
            ("scope", CellKind::Symbol),
            ("kind", CellKind::Symbol),
            ("name", CellKind::Symbol),
            ("entity", CellKind::Node),
            ("file", CellKind::File),
            ("span", CellKind::Span),
        ]
        .map(|(name, kind)| ShapeColumn {
            name: name.to_owned().into(),
            kind,
        })
        .to_vec(),
    )
}

pub(crate) fn capture() -> OperatorCall {
    OperatorCall::Capture(crate::CaptureArguments {
        from: 0.into(),
        path: "name".to_owned().into(),
        pattern: "{a}{b}".to_owned().into(),
        captures: ["a", "b"].map(|n| n.to_owned().into()).to_vec(),
        separator: crate::CaptureSeparator::Unwritten,
    })
}
pub(crate) fn column(name: &str) -> PlanExpression {
    PlanExpression::Column(ExpressionColumn {
        alias: SourceAlias::Unwritten,
        column: name.to_owned().into(),
    })
}
pub(crate) fn literal(text: &str) -> PlanExpression {
    PlanExpression::Literal(PlanConstant::Text(text.to_owned().into()))
}
pub(crate) fn select(expr: PlanExpression) -> OperatorCall {
    let OperatorCall::Select(mut select) = all_selected() else {
        panic!("expected the registered operator shape")
    };
    select.condition = RowCondition::Tested(expr.into());
    OperatorCall::Select(select)
}
pub(crate) fn equals(col: &str, text: &str) -> OperatorCall {
    select(PlanExpression::Compare(RowComparison {
        comparator: Comparator::Equal,
        left: Box::new(column(col)),
        right: Box::new(literal(text)),
    }))
}
pub(crate) fn project(names: &[&str]) -> OperatorCall {
    OperatorCall::Project(crate::ProjectArguments {
        from: 0.into(),
        columns: names.iter().map(|n| (*n).to_owned().into()).collect(),
    })
}
pub(crate) fn extend(fields: Vec<(&str, PlanConstant)>) -> OperatorCall {
    OperatorCall::Extend(crate::ExtendArguments {
        from: 0.into(),
        values: fields
            .into_iter()
            .map(|(name, value)| ExtendedValue {
                name: name.to_owned().into(),
                value,
            })
            .collect(),
    })
}
pub(crate) fn number(n: i64) -> PlanConstant {
    PlanConstant::Number(crate::PlanNumber::Whole(n.into()))
}
pub(crate) fn between() -> OperatorCall {
    OperatorCall::SpanBetween(crate::SpanBetweenArguments {
        from: 0.into(),
        start: "span".to_owned().into(),
        end: "span".to_owned().into(),
        output: "between".to_owned().into(),
    })
}
pub(crate) fn faulting(
    total: usize,
    map_fault: usize,
    filter_fault: usize,
) -> Work<
    instrumentation::recording::Recorder,
    impl ryo_tree::tree_read::interface::TreeReadServicePort,
    impl ryo_symbols::intern::interface::InternServicePort,
    impl ryo_operators::prefix::interface::PrefixServicePort,
> {
    fault_program(total, map_fault, filter_fault, false)
}

pub(crate) fn fault_program(
    total: usize,
    map_fault: usize,
    filter_fault: usize,
    has_tail: bool,
) -> Work<
    instrumentation::recording::Recorder,
    impl ryo_tree::tree_read::interface::TreeReadServicePort,
    impl ryo_symbols::intern::interface::InternServicePort,
    impl ryo_operators::prefix::interface::PrefixServicePort,
> {
    let filter = select(PlanExpression::Call(crate::FunctionCall {
        function: crate::Function::Matches,
        arguments: vec![column("name"), column("name")],
    }));
    let mut calls = vec![(between(), vec![relation()]), (filter, vec![node(0)])];
    if has_tail {
        calls.push((extend(vec![("one", number(1))]), vec![node(1)]));
    }
    file(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(instrumentation::Off),
        &calls,
        &["a", "["],
        (0..total).map(move |i| {
            (
                if i == filter_fault { "[" } else { "a" },
                if i == map_fault {
                    (2_u64 << 32_u32) | 1
                } else {
                    1
                },
            )
        }),
        instrumentation::recording::Recorder::default(),
    )
    .unwrap()
}
pub(crate) fn output<I>(
    work: &mut Work<
        I,
        impl ryo_tree::tree_read::interface::TreeReadServicePort,
        impl ryo_symbols::intern::interface::InternServicePort,
        impl ryo_operators::prefix::interface::PrefixServicePort,
    >,
    ordinal: u32,
) -> Result<Vec<Vec<u64>>, OperatorFault>
where
    I: Instruments,
{
    match test_worker::at(work, ordinal.into())? {
        crate::NodeTable::Materialized(table) => Ok(table.rows_as_words()),
        crate::NodeTable::Empty => Ok(Vec::new()),
        crate::NodeTable::Absent => Err(OperatorFault::NotRun),
    }
}
pub(crate) fn text<I>(
    work: &mut Work<
        I,
        impl ryo_tree::tree_read::interface::TreeReadServicePort,
        impl ryo_symbols::intern::interface::InternServicePort,
        impl ryo_operators::prefix::interface::PrefixServicePort,
    >,
    id: u64,
) -> Vec<u8>
where
    I: Instruments,
{
    let bytes = ryo_symbols::lookup::types::TextBytes::from(
        &work.context.dictionary[u32::try_from(id).unwrap().into()],
    );
    <&[u8]>::from(bytes).to_vec()
}

/// The original three stages keep the authored name and node, add seven and project the result.
pub(crate) fn three_stages(size: usize) -> (u64, Vec<Vec<u64>>) {
    let names = ["a", "b", "ab"];
    let calls = [
        (project(&["name", "node"]), vec![relation()]),
        (extend(vec![("seven", number(7))]), vec![node(0)]),
        (project(&["name", "seven"]), vec![node(1)]),
    ];
    let mut work = file(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(instrumentation::Off),
        &calls,
        &names,
        (0..size).map(|i| (names[i % 3], 1)),
        instrumentation::Off,
    )
    .unwrap();
    let rows = output(&mut work, 2).unwrap();
    (
        u64::from(crate::run::service::counts(&work.worker).step_runs),
        rows,
    )
}

/// A select whose two inputs match on a named pair; project each requested source column.
pub(crate) fn join(left: &str, right: &str, outputs: &[(&str, &str, &str)]) -> OperatorCall {
    let alias = |side: &str| SourceAlias::Written(side.to_owned().into());
    let field = |src: &str, name: &str| {
        PlanExpression::Column(ExpressionColumn {
            alias: alias(src),
            column: name.to_owned().into(),
        })
    };
    let OperatorCall::Select(mut args) = all_selected() else {
        panic!("expected the registered operator shape")
    };
    args.sources = ["l", "r"]
        .into_iter()
        .enumerate()
        .map(|(i, n)| crate::SelectSource {
            step: i.into(),
            alias: alias(n),
        })
        .collect();
    args.columns = crate::SelectedColumns::Items(
        outputs
            .iter()
            .map(|&(result, side, name)| crate::SelectItem {
                name: result.to_owned().into(),
                value: field(side, name),
            })
            .collect::<Vec<_>>()
            .into(),
    );
    args.condition = RowCondition::Tested(
        PlanExpression::Compare(RowComparison {
            comparator: Comparator::Equal,
            left: Box::new(field("l", left)),
            right: Box::new(field("r", right)),
        })
        .into(),
    );
    OperatorCall::Select(args)
}

/// The upstream span fails first in the whole worker. With that fault removed, the same
/// captured row must still contain the refused expression in the correct position.
pub(crate) fn check_pattern_site(total: usize, at: usize) {
    let mut work = faulting(total, usize::MAX, at);
    let failure = output(&mut work, 1).unwrap_err();
    assert!(
        matches!(&failure, OperatorFault::InvalidPattern(detail) if detail.pattern.as_ref()=="["),
        "{failure:?}"
    );
    let source = output(&mut work, 0).unwrap();
    let bad_id = source[at][3];
    assert_eq!(text(&mut work, bad_id), b"[");
    assert_eq!(source.iter().filter(|row| row[3] == bad_id).count(), 1);
}

/// Selects every physical row and column from an input.
pub(crate) fn all_selected() -> OperatorCall {
    OperatorCall::Select(crate::SelectArguments {
        sources: vec![crate::SelectSource {
            alias: SourceAlias::Unwritten,
            step: 0.into(),
        }],
        columns: crate::SelectedColumns::All,
        condition: RowCondition::Every,
        probe: crate::ProbeMark::Unmarked,
        count: crate::CountMark::Unmarked,
    })
}

/// Restore the historical Defines node, refinement and name to distinct physical columns.
pub(crate) fn relational(
    steps: &[(OperatorCall, Vec<PlanInput<'static>>)],
    input: &[(&str, &str)],
) -> Result<Vec<Vec<u64>>, OperatorFault> {
    use ryo_symbols::intern::interface::InternServicePort as _;

    let fixture_words = ryo_symbols::factory::new(instrumentation::Off);
    let mut dictionary =
        fixture_words.layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
    let mut identifier = |text: &str| {
        u64::from(u32::from(
            fixture_words.intern(&mut dictionary, text.as_bytes().into()),
        ))
    };
    for text in ["r1", "r2", "a", "b"] {
        let _id = identifier(text);
    }
    let shape = Shape::from(
        [
            ("node", CellKind::Node),
            ("kind", CellKind::Symbol),
            ("name", CellKind::Symbol),
        ]
        .map(|(name, kind)| ShapeColumn {
            name: name.to_owned().into(),
            kind,
        })
        .to_vec(),
    );
    let rows: Vec<_> = input
        .iter()
        .enumerate()
        .map(|(ordinal, &(kind, name))| {
            [
                u64::try_from(ordinal).unwrap(),
                identifier(kind),
                identifier(name),
            ]
        })
        .collect();
    let table = TestTable::from_rows(
        &shape,
        &rows.iter().map(<[_; 3]>::as_slice).collect::<Vec<_>>(),
    );
    let calls = steps
        .iter()
        .map(|(call, inputs)| (call, inputs.as_slice()))
        .collect::<Vec<_>>();
    let mut work = test_worker::using_dictionary(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(instrumentation::Off),
        &calls,
        &[shape],
        vec![table],
        instrumentation::Off,
        dictionary,
    )?;
    output(&mut work, u32::try_from(steps.len() - 1).unwrap())
}
