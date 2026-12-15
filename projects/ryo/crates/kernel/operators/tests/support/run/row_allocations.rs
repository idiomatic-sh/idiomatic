//! Measure warmed rowset, interval and posting operations through the public worker.
use super::{builder, tables::TestTable};
use instrumentation::Off;
use ryo_operators as ops;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_table::{
    stored_read::interface::StoredReadServicePort as _,
    table::{
        schema::Shape,
        types::{CellKind, ColumnName, ShapeColumn},
    },
};

pub(crate) fn name(text: &str) -> ColumnName {
    text.to_owned().into()
}
pub(crate) fn shape(names: &[&str]) -> Shape {
    names
        .iter()
        .map(|text| ShapeColumn {
            name: name(text),
            kind: CellKind::Number,
        })
        .collect::<Vec<_>>()
        .into()
}
/// Count only allocations between entering and returning from the real public Run call.
fn read(
    work: &mut builder::Work<
        Off,
        impl ryo_tree::tree_read::interface::TreeReadServicePort,
        impl ryo_symbols::intern::interface::InternServicePort,
        impl ryo_operators::prefix::interface::PrefixServicePort,
    >,
) -> (u64, usize, Vec<Vec<u64>>) {
    let before = dhat::HeapStats::get().total_blocks;
    let result = builder::execute(work).expect("operator fixture must execute");
    let blocks = dhat::HeapStats::get().total_blocks - before;
    let (rows, words) = match result {
        ops::NodeTable::Materialized(table) => {
            let width = table.names().count();
            let words = table.rows_as_words();
            assert!(
                words.iter().all(|row| row.len() == width),
                "all output rows match the declared width"
            );
            (usize::from(table.reader().rows()), words)
        }
        ops::NodeTable::Empty => (0, Vec::new()),
        ops::NodeTable::Absent => panic!("operator never ran"),
    };
    ops::run::service::ended(&mut work.worker);
    (blocks, rows, words)
}
pub(crate) fn rounds(
    op: &ops::OperatorCall,
    shapes: &[Shape],
    data: Vec<TestTable>,
    expected: usize,
) -> [u64; 2] {
    let inputs = (0..shapes.len())
        .map(|index| ops::PlanInput::Relation(u32::try_from(index).unwrap().into()));
    let mut work = builder::restore(
        builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        op,
        inputs,
        shapes,
        data,
        Off,
    )
    .expect("admitted graph");
    let [cold, warm] = [read(&mut work), read(&mut work)];
    assert_eq!([cold.1, warm.1], [expected, expected], "{op:?}");
    assert_eq!(cold.2, warm.2, "warm output words or order changed: {op:?}");
    [cold.0, warm.0]
}

pub(crate) fn keyed(size: usize, answering: bool) -> u64 {
    let fixture_words = ryo_symbols::factory::new(Off);
    let (schema, data, mut dictionary) = defines(size, false);
    let n1 = u64::from(u32::from(
        fixture_words.intern(&mut dictionary, b"n1".as_slice().into()),
    ));
    let rows = data.rows_as_words();
    let expr = ops::PlanExpression::Compare(ops::RowComparison {
        comparator: ops::Comparator::Equal,
        left: Box::new(ops::PlanExpression::Column(ops::ExpressionColumn {
            alias: ops::SourceAlias::Unwritten,
            column: name("name"),
        })),
        right: Box::new(ops::PlanExpression::Literal(ops::PlanConstant::Text(
            (if answering { "n1" } else { "absent" }).to_owned().into(),
        ))),
    });
    let select = ops::OperatorCall::Select(ops::SelectArguments {
        sources: vec![ops::SelectSource {
            alias: ops::SourceAlias::Unwritten,
            step: 0.into(),
        }],
        columns: ops::SelectedColumns::All,
        condition: ops::RowCondition::Tested(expr.into()),
        probe: ops::ProbeMark::Unmarked,
        count: ops::CountMark::Unmarked,
    });
    let input = [ops::PlanInput::Relation(0.into())];
    let mut work = builder::using_dictionary(
        builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[(&select, &input), (&select, &input)],
        &[schema],
        vec![data.clone()],
        Off,
        dictionary,
    )
    .expect("two selects over one dictionary");
    assert_eq!(
        data.reader()
            .postings()
            .iter()
            .filter(|slot| slot.get().is_some())
            .count(),
        0,
        "postings begin cold"
    );
    let mut blocks = 0;
    for _ in 0_u8..2 {
        let before = dhat::HeapStats::get().total_blocks;
        let outputs =
            [0, 1].map(|node| builder::at(&mut work, node.into()).expect("selects execute"));
        blocks = dhat::HeapStats::get().total_blocks - before;
        assert_eq!(
            data.reader()
                .postings()
                .iter()
                .filter(|slot| slot.get().is_some())
                .count(),
            1,
            "both readers share a single built index"
        );
        for output in outputs {
            match output {
                ops::NodeTable::Empty => assert!(!answering, "the absent spelling emits no rows"),
                ops::NodeTable::Materialized(table) => {
                    let found = table.rows_as_words();
                    let expected = rows
                        .iter()
                        .filter(|row| answering && row[3] == n1)
                        .collect::<Vec<_>>();
                    assert!(
                        found
                            .iter()
                            .map(Vec::as_slice)
                            .eq(expected.iter().map(|row| row.as_slice())),
                        "the filter preserves exactly the original matching tuples"
                    );
                }
                ops::NodeTable::Absent => panic!("expected selection"),
            }
        }
        ops::run::service::ended(&mut work.worker);
    }
    blocks
}
/// Reproduce the original seven-column Defines relation and its load dictionary.
fn defines(
    size: usize,
    repeat: bool,
) -> (Shape, TestTable, ryo_symbols::intern::types::Dictionary) {
    use ryo_symbols::intern::interface::InternServicePort as _;

    let fixture_words = ryo_symbols::factory::new(Off);
    let schema = [
        ("node", CellKind::Node),
        ("kind", CellKind::Symbol),
        ("short", CellKind::Symbol),
        ("name", CellKind::Symbol),
        ("scope", CellKind::Node),
        ("file", CellKind::File),
        ("span", CellKind::Span),
    ]
    .map(|(field, kind)| ShapeColumn {
        name: name(field),
        kind,
    })
    .into_iter()
    .collect::<Vec<_>>()
    .into();
    let mut dictionary =
        fixture_words.layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
    let [kind, n0, n1, n2, n3, _] = ["kind", "n0", "n1", "n2", "n3", "absent"].map(|text| {
        u64::from(u32::from(
            fixture_words.intern(&mut dictionary, text.as_bytes().into()),
        ))
    });
    let rows = (0..size)
        .zip([n0, n1, n2, n3].into_iter().cycle())
        .map(|(at, id)| {
            let node = u64::try_from(if repeat { at % 4 } else { at }).expect("fixture fits");
            [node, kind, kind, id, node, 0, 0]
        })
        .collect::<Vec<_>>();
    let data = TestTable::from_rows(
        &schema,
        &rows.iter().map(<[u64; 7]>::as_slice).collect::<Vec<_>>(),
    );
    (schema, data, dictionary)
}

/// Observe every emitted node, then return both the warm block and byte count.
pub(crate) fn all_emitted(
    work: &mut builder::Work<
        Off,
        impl ryo_tree::tree_read::interface::TreeReadServicePort,
        impl ryo_symbols::intern::interface::InternServicePort,
        impl ryo_operators::prefix::interface::PrefixServicePort,
    >,
    row_counts: &[usize],
    mut check: impl FnMut(usize, &TestTable),
) -> (u64, u64) {
    let mut price = (0, 0);
    for round in 0_u8..2 {
        let before = dhat::HeapStats::get();
        for node in 0..row_counts.len() {
            let id = u32::try_from(node).expect("fixture node fits").into();
            drop(builder::at(work, id).expect("node ran"));
        }
        let after = dhat::HeapStats::get();
        price = (
            after.total_blocks - before.total_blocks,
            after.total_bytes - before.total_bytes,
        );
        for (node, expected) in row_counts.iter().enumerate() {
            match ops::run::service::table(
                &work.worker,
                u32::try_from(node).expect("fixture node fits").into(),
            ) {
                ops::NodeTable::Empty => {
                    assert_eq!(*expected, 0, "empty output has no logical rows");
                }
                ops::NodeTable::Materialized(table) => {
                    assert_eq!(
                        usize::from(table.reader().rows()),
                        *expected,
                        "emitted cardinality for node {node}"
                    );
                    check(node, &table);
                }
                ops::NodeTable::Absent => panic!("expected emitted node"),
            }
        }
        ops::run::service::ended(&mut work.worker);
        if round == 1 {
            let after_end = dhat::HeapStats::get();
            assert_eq!(
                after_end.curr_bytes, before.curr_bytes,
                "warmed round must not leak retained heap bytes after ended(): before={} after_end={}",
                before.curr_bytes, after_end.curr_bytes,
            );
        }
    }
    price
}

pub(crate) fn sets(size: usize, answering: bool) -> u64 {
    let (schema, data, dictionary) = defines(size, !answering);
    let union = ops::OperatorCall::Union(ops::UnionArguments {
        left: 0.into(),
        right: 1.into(),
        extra: Vec::new(),
    });
    let intersect = ops::OperatorCall::Intersection(ops::SetArguments {
        left: 0.into(),
        right: 1.into(),
        written_inputs: ops::StepInputs(vec![0.into(), 1.into()]),
    });
    let project = ops::OperatorCall::Project(ops::ProjectArguments {
        from: 0.into(),
        columns: vec![name("node"), name("name")],
    });
    let one = [ops::PlanInput::Relation(0.into())];
    let both = [one[0], one[0]];
    let mut work = builder::using_dictionary(
        builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[(&union, &both), (&intersect, &both), (&project, &one)],
        &[schema],
        vec![data.clone()],
        Off,
        dictionary,
    )
    .expect("set programs bind");
    let count = if answering { size } else { 4 };
    all_emitted(&mut work, &[count; 3], |node, table| {
        let columns = if node == 2 {
            vec![0, 3]
        } else {
            (0..7).collect()
        };
        let input = data.reader();
        let output = table.reader();
        for row in 0..u32::try_from(count).expect("fixture rows") {
            for (out, col) in columns.iter().enumerate() {
                assert_eq!(
                    output.cell(
                        row.into(),
                        u32::try_from(out).expect("fixture column").into()
                    ),
                    input.cell(row.into(), (*col).into()),
                    "set output field {out} equals source field {col} at row {row}"
                );
            }
        }
    })
    .0
}
pub(crate) fn intervals(size: usize, words: bool) -> u64 {
    let (schema, data, dictionary) = defines(size, false);
    let bounds = ops::OperatorCall::SpanBounds(ops::SpanBoundsArguments {
        from: 0.into(),
        span: name("span"),
        start_output: name("start"),
        end_output: name("end"),
    });
    let between = ops::OperatorCall::SpanBetween(ops::SpanBetweenArguments {
        from: 0.into(),
        start: name("span"),
        end: name("span"),
        output: name("between"),
    });
    let spell = ops::OperatorCall::Words(ops::WordsArguments {
        from: 0.into(),
        text: name("name"),
        word: name("word"),
    });
    let one = [ops::PlanInput::Relation(0.into())];
    let calls = if words {
        vec![(&spell, one.as_slice())]
    } else {
        vec![(&bounds, one.as_slice()), (&between, one.as_slice())]
    };
    let mut work = builder::using_dictionary(
        builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &calls,
        &[schema],
        vec![data.clone()],
        Off,
        dictionary,
    )
    .expect("span programs bind");
    all_emitted(&mut work, &vec![size; calls.len()], |node, table| {
        let input = data.reader();
        let output = table.reader();
        for row in 0..u32::try_from(size).expect("fixture rows") {
            let id = row.into();
            for col in 0..7 {
                assert_eq!(
                    output.cell(id, col.into()),
                    input.cell(id, col.into()),
                    "interval operation preserves input field {col}"
                );
            }
            let extra = if words {
                input.cell(id, 3.into())
            } else {
                0.into()
            };
            assert_eq!(
                output.cell(id, 7.into()),
                extra,
                "the derived first field has its original value"
            );
            if !words && node == 0 {
                assert_eq!(
                    output.cell(id, 8.into()),
                    0.into(),
                    "the empty source span ends at zero"
                );
            }
        }
    })
    .0
}
