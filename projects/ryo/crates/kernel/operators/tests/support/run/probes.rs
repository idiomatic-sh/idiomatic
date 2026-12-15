//! The original paired Defines file and physical wide tree used by the probe contracts.
#![cfg(test)]
use crate::test_streams::{
    all_selected, column, definitions, join, literal, node, relation, select, with_definitions,
};
use crate::test_worker::{self, Work};
use crate::{
    Function, FunctionCall, OperatorCall, PlanExpression, PlanInput, SetArguments, StepInputs,
};
use instrumentation::Off;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
type Steps = Vec<(OperatorCall, Vec<PlanInput<'static>>)>;
pub(crate) fn paired(
    calls: &Steps,
    size: usize,
) -> Work<
    Off,
    impl ryo_tree::tree_read::interface::TreeReadServicePort + use<>,
    impl ryo_symbols::intern::interface::InternServicePort + use<>,
    impl ryo_operators::prefix::interface::PrefixServicePort + use<>,
> {
    let names = (0..size.div_ceil(2))
        .map(|i| format!("n{i}"))
        .collect::<Vec<_>>();
    let names = names.iter().map(String::as_str).collect::<Vec<_>>();
    let words = ryo_symbols::factory::new(Off);
    let (physical, dictionary) = definitions(&words, &names, (0..size).map(|i| (names[i / 2], 1)));
    with_definitions(
        crate::builder::empty_tree(),
        words,
        calls,
        &physical,
        Off,
        dictionary,
    )
    .unwrap()
}
pub(crate) fn both() -> OperatorCall {
    join(
        "name",
        "name",
        &[("left", "l", "node"), ("right", "r", "node")],
    )
}
pub(crate) fn filter(function: Function, word: &str) -> OperatorCall {
    select(PlanExpression::Call(FunctionCall {
        function,
        arguments: vec![column("name"), literal(word)],
    }))
}
pub(crate) fn set() -> SetArguments {
    SetArguments {
        left: 0.into(),
        right: 1.into(),
        written_inputs: StepInputs(vec![0.into(), 1.into()]),
    }
}
pub(crate) fn anti() -> OperatorCall {
    OperatorCall::Antijoin(crate::AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["name".to_owned().into()],
        right_on: vec!["name".to_owned().into()],
    })
}
pub(crate) fn candidate_rows(size: usize) -> Vec<Vec<u64>> {
    (0..u64::try_from(size).unwrap())
        .map(|i| vec![i, i / 2, i / 2, i / 2, i, 0, 1])
        .collect()
}
pub(crate) fn wide_tree() -> Work<
    Off,
    impl ryo_tree::tree_read::interface::TreeReadServicePort,
    impl ryo_symbols::intern::interface::InternServicePort,
    impl ryo_operators::prefix::interface::PrefixServicePort,
> {
    use crate::test_tables::TestTable;
    use crate::{NativeExtent, TreeForm, TreeInput};
    use ryo_symbols::intern::interface::InternServicePort as _;
    use ryo_table::table::{
        schema::Shape,
        types::{CellKind, ShapeColumn},
    };
    use ryo_tree::tree_events::interface::TreeEventsServicePort as _;

    let fixture_words = ryo_symbols::factory::new(Off);
    let shape = |fields: &[(&str, CellKind)]| {
        Shape::from(
            fields
                .iter()
                .map(|&(name, kind)| ShapeColumn {
                    name: name.to_owned().into(),
                    kind,
                })
                .collect::<Vec<_>>(),
        )
    };
    let defs = shape(&[
        ("node", CellKind::Node),
        ("scope", CellKind::Symbol),
        ("kind", CellKind::Symbol),
        ("name", CellKind::Symbol),
        ("entity", CellKind::Node),
        ("file", CellKind::File),
        ("span", CellKind::Span),
    ]);
    let edges = shape(&[
        ("parent", CellKind::Node),
        ("child", CellKind::Node),
        ("ordinal", CellKind::Number),
        ("field", CellKind::Symbol),
        ("file", CellKind::File),
    ]);
    let mut dict = fixture_words.layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
    let word = u64::from(u32::from(
        fixture_words.intern(&mut dict, b"word".as_slice().into()),
    ));
    let field = u64::from(u32::from(
        fixture_words.intern(&mut dict, b"".as_slice().into()),
    ));
    let positions = (0..5_101_u64)
        .map(|i| [i, word, word, word, i, 0, 0])
        .collect::<Vec<_>>();
    let rows = TestTable::from_rows(
        &defs,
        &positions.iter().map(<[_; 7]>::as_slice).collect::<Vec<_>>(),
    );
    let edge = PlanInput::Tree(TreeInput {
        relation: 1.into(),
        catalog: ryo_relations::catalog::types::Relation::SyntaxChild,
        slot: 0.into(),
        form: TreeForm::Edges,
        columns: &[],
    });
    let inner = join(
        "node",
        "parent",
        &[
            ("left", "l", "node"),
            ("right", "r", "parent"),
            ("child", "r", "child"),
        ],
    );
    let original = join(
        "node",
        "parent",
        &[("left", "l", "node"), ("right", "r", "parent")],
    );
    let mut worker = test_worker::using_dictionary(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[
            (&all_selected(), &[relation()][..]),
            (&original, &[node(0), edge][..]),
            (&inner, &[node(0), edge][..]),
        ],
        &[defs, edges],
        vec![rows],
        Off,
        dict,
    )
    .unwrap();
    worker.input.extent = NativeExtent::Whole;
    worker.input.grammar_fields = TestTable::vocabulary([field.into()]);
    let tree = worker.input.tree.writer(5_101.into());
    tree.enter_node(1.into(), 0.into(), 0.into());
    for i in 0..1_700_u32 {
        let at = i * 5;
        tree.enter_node(3.into(), 0.into(), at.into());
        tree.token(2.into(), 0.into(), at.into(), (at + 2).into());
        tree.token(2.into(), 0.into(), (at + 2).into(), (at + 4).into());
        tree.leave_node((at + 4).into());
    }
    tree.leave_node(8_500.into());
    let _sealed = tree.finished();
    worker
}

/// Attach the original suffix condition to the join's right-hand row in the same kernel.
pub(crate) fn filtered_pair() -> OperatorCall {
    use crate::{ExpressionColumn, ExpressionPair, RowCondition, SourceAlias};
    let OperatorCall::Select(mut pair) = both() else {
        panic!("expected the two-source select")
    };
    let RowCondition::Tested(equal) = pair.condition else {
        panic!("expected the two-source select")
    };
    let right = PlanExpression::Column(ExpressionColumn {
        alias: SourceAlias::Written("r".to_owned().into()),
        column: "name".to_owned().into(),
    });
    pair.condition = RowCondition::Tested(
        PlanExpression::And(ExpressionPair {
            left: Box::new(crate::compare::service::expression(&equal).clone()),
            right: Box::new(PlanExpression::Call(FunctionCall {
                function: Function::EndsWith,
                arguments: vec![right, literal("1")],
            })),
        })
        .into(),
    );
    OperatorCall::Select(pair)
}
pub(crate) fn left_columns() -> [(&'static str, &'static str, &'static str); 7] {
    ["node", "scope", "kind", "name", "entity", "file", "span"].map(|name| (name, "l", name))
}
/// Build fresh tables for all source identities using one stable spelling map.
pub(crate) fn indexed_inputs(
    names: &[&str],
    shape: &ryo_table::table::schema::Shape,
    shared: bool,
) -> Vec<crate::test_tables::TestTable> {
    use crate::test_tables::TestTable;
    let rows = names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let id = u64::try_from(i).unwrap();
            let word = u64::try_from(
                ["n1", "n2", "a"]
                    .iter()
                    .position(|value| value == name)
                    .unwrap(),
            )
            .unwrap();
            [id, word, word, word, id, 0, 1]
        })
        .collect::<Vec<_>>();
    let refs = rows.iter().map(<[_; 7]>::as_slice).collect::<Vec<_>>();
    let make = || TestTable::from_rows(shape, &refs);
    let right = make();
    let mut tables = vec![make(), right.clone()];
    tables.extend(std::iter::repeat_with(|| if shared { right.clone() } else { make() }).take(2));
    tables
}
pub(crate) fn indexed_worker(
    calls: &Steps,
    names: &[&str],
    shared: bool,
) -> Work<
    Off,
    impl ryo_tree::tree_read::interface::TreeReadServicePort + use<>,
    impl ryo_symbols::intern::interface::InternServicePort + use<>,
    impl ryo_operators::prefix::interface::PrefixServicePort + use<>,
> {
    use ryo_symbols::{intern::interface::InternServicePort as _, lookup::types::FrozenDictionary};
    use ryo_table::table::{
        schema::Shape,
        types::{CellKind, ShapeColumn},
    };

    let fixture_words = ryo_symbols::factory::new(Off);
    let shape = Shape::from(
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
    );
    let mut dict = fixture_words.layer(&FrozenDictionary::default());
    for name in ["n1", "n2", "a"] {
        let _key = fixture_words.intern(&mut dict, name.as_bytes().into());
    }
    let steps = calls
        .iter()
        .map(|(call, inputs)| (call, inputs.as_slice()))
        .collect::<Vec<_>>();
    test_worker::using_dictionary(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &steps,
        &vec![shape.clone(); 4],
        indexed_inputs(names, &shape, shared),
        Off,
        dict,
    )
    .unwrap()
}
pub(crate) const FILES: [&[&str]; 2] = [&["n1", "n2", "n1", "a"], &["n2", "a", "n2"]];

pub(crate) fn join_steps(last: PlanInput<'static>) -> Steps {
    use crate::test_streams::{equals, project};
    vec![
        (equals("name", "n1"), vec![relation()]),
        (project(&["name", "node"]), vec![relation()]),
        (
            join(
                "name",
                "name",
                &[("left", "l", "node"), ("right", "r", "entity")],
            ),
            vec![relation(), PlanInput::Relation(1.into())],
        ),
        (
            join("name", "name", &[("right", "r", "node")]),
            vec![node(0), PlanInput::Relation(2.into())],
        ),
        (
            join(
                "name",
                "name",
                &[
                    ("left", "l", "node"),
                    ("span", "r", "span"),
                    ("right", "r", "node"),
                ],
            ),
            vec![node(1), last],
        ),
    ]
}

pub(crate) fn populated(
    worker: &Work<
        Off,
        impl ryo_tree::tree_read::interface::TreeReadServicePort,
        impl ryo_symbols::intern::interface::InternServicePort,
        impl ryo_operators::prefix::interface::PrefixServicePort,
    >,
) -> usize {
    let mut separate = std::collections::HashSet::new();
    for table in &worker.input.tables[1..] {
        if let Some(postings) = table.reader().postings()[3].get() {
            let _new_source = separate.insert(std::ptr::from_ref(postings));
        }
    }
    separate.len()
}

pub(crate) fn bad_regex(fault: crate::OperatorFault) -> String {
    let crate::OperatorFault::InvalidPattern(detail) = fault else {
        panic!("wrong fault: {fault:?}")
    };
    assert!(detail.reason.as_ref().contains("unclosed character class"));
    String::from(detail.pattern)
}

/// Independent physical answer for one root with 1,700 branches, each holding two tokens.
pub(crate) fn tree_edges() -> Vec<Vec<u64>> {
    let mut rows = (1..=1_700_u64)
        .map(|line| vec![0, 0, line])
        .collect::<Vec<_>>();
    for line in 0..1_700_u64 {
        let parent = line + 1;
        rows.extend([
            vec![parent, parent, 1_701 + 2 * line],
            vec![parent, parent, 1_702 + 2 * line],
        ]);
    }
    rows
}

/// Install a valid posting list from different rows in the same table slot, without altering call inputs.
pub(crate) fn plant_foreign_postings(
    worker: &Work<
        Off,
        impl ryo_tree::tree_read::interface::TreeReadServicePort,
        impl ryo_symbols::intern::interface::InternServicePort,
        impl ryo_operators::prefix::interface::PrefixServicePort,
    >,
    shape: &ryo_table::table::schema::Shape,
) {
    use ryo_table::table_read::interface::TableReadServicePort as _;
    // Keep the bound plan and the real rows intact, but plant genuine postings from different rows
    // into just the last probe's right table. All stored row positions stay in bounds.
    let last = worker.input.tables[3].reader();
    let foreign = indexed_inputs(&["a"; 2], shape, false);
    let foreign = foreign[1].reader();
    let _actual_rows = foreign.rows_of(3.into(), 2.into());
    last.postings()[3]
        .set(foreign.postings()[3].get().unwrap().clone())
        .expect("right table has not been read");
}

/// Independent nested-loop membership of the three original probe projections.
pub(crate) fn original_pairs(names: &[&str], ordinal: u32) -> Vec<Vec<u64>> {
    names
        .iter()
        .enumerate()
        .flat_map(|(left, &lhs)| {
            names.iter().enumerate().filter_map(move |(right, &rhs)| {
                if lhs != rhs || (ordinal == 3 && lhs != "n1") {
                    return None;
                }
                let left = u64::try_from(left).unwrap();
                let right = u64::try_from(right).unwrap();
                Some(match ordinal {
                    2 => vec![left, right],
                    3 => vec![right],
                    _ => vec![left, 1, right],
                })
            })
        })
        .collect::<Vec<_>>()
}

/// Compare each real symbol spelling to its own regexp.
pub(crate) fn self_pattern() -> OperatorCall {
    select(PlanExpression::Call(FunctionCall {
        function: Function::Matches,
        arguments: vec![column("name"), column("name")],
    }))
}

/// Build the original file("word",group("word")) over the bytes "abcd".
/// Build 139 stores nodes before tokens. Recover the historical encounter ordinals
/// from these four distinct kind/span pairs, independently of the axis under test.
pub(crate) fn hierarchy(
    file: &mut impl ryo_tree::tree_read::interface::TreeReadServicePort,
) -> [u32; 4] {
    let sink = file.writer(4.into());
    sink.enter_node(1.into(), 0.into(), 0.into());
    sink.token(2.into(), 0.into(), 0.into(), 1.into());
    sink.enter_node(3.into(), 0.into(), 1.into());
    sink.token(2.into(), 0.into(), 1.into(), 2.into());
    sink.leave_node(2.into());
    sink.leave_node(2.into());
    let tree = sink.finished();
    [(1, 0), (2, 0), (3, 1), (2, 1)].map(|(kind, start)| {
        (0_u32..4)
            .find(|at| {
                tree.kind_of((*at).into()) == kind.into()
                    && tree.span_of((*at).into()).start == start.into()
            })
            .expect("one original kind and span")
    })
}
