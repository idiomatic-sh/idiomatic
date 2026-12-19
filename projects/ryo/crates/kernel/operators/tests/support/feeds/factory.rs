//! Logical programs and physical rows of the original fed and combined cases.
#![cfg(test)]
use crate::tables::Store;
use crate::test_streams::{equals, extend, node, number, project, relation, select};
use crate::test_tables::TestTable;
use crate::test_worker::Work;
use crate::{
    compare::types::Comparator, compare::types::ExpressionColumn, compare::types::ExpressionPair,
    compare::types::PlanConstant, compare::types::PlanExpression, compare::types::RowComparison,
    compare::types::SourceAlias, operands::types::RowCondition, operands::types::StepInputs,
    operator_catalog::types::AntijoinArguments, operator_catalog::types::GroupCountArguments,
    operator_catalog::types::OperatorCall as Call, operator_catalog::types::SetArguments,
    operator_catalog::types::UnionArguments, prepare::types::PlanInput, test_streams, test_worker,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_operators::run::interface::RunServicePort;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ColumnName, ShapeColumn};
use ryo_tree::tree_read::interface::TreeReadServicePort;

type Steps = Vec<(Call, Vec<PlanInput<'static>>)>;
fn name(value: &str) -> ColumnName {
    value.to_owned().into()
}
pub(crate) fn names(columns: &[&str]) -> Vec<ColumnName> {
    columns.iter().map(|x| name(x)).collect()
}
fn fields(columns: &[(&str, CellKind)]) -> Shape {
    Shape::from(
        columns
            .iter()
            .map(|&(n, kind)| ShapeColumn {
                name: name(n),
                kind,
            })
            .collect::<Vec<_>>(),
    )
}
pub(crate) fn one(call: Call) -> (Call, Vec<PlanInput<'static>>) {
    (call, vec![relation()])
}
fn from(call: Call, n: u32) -> (Call, Vec<PlanInput<'static>>) {
    (call, vec![node(n)])
}
fn union() -> Call {
    Call::Union(UnionArguments {
        left: 0.into(),
        right: 1.into(),
        extra: Vec::new(),
    })
}
fn anti(keys: &[&str]) -> Call {
    Call::Antijoin(AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: names(keys),
        right_on: names(keys),
    })
}
/// The second join of the original case program filters the right-hand kind.
fn filtered_join() -> Call {
    let Call::Select(mut args) = test_streams::join(
        "name",
        "name",
        &[("name", "l", "name"), ("right", "r", "id")],
    ) else {
        panic!("expected the registered operator shape")
    };
    let RowCondition::Tested(pair) = args.condition else {
        panic!("expected the registered operator shape")
    };
    let predicate = PlanExpression::Compare(RowComparison {
        comparator: Comparator::Equal,
        left: Box::new(PlanExpression::Column(ExpressionColumn {
            alias: SourceAlias::Written("r".to_owned().into()),
            column: name("refinement"),
        })),
        right: Box::new(test_streams::literal("other")),
    });
    args.condition = RowCondition::Tested(
        PlanExpression::And(ExpressionPair {
            left: Box::new(pair.as_ref().clone()),
            right: Box::new(predicate),
        })
        .into(),
    );
    Call::Select(args)
}
/// Thirty operations of the archived text program, including the two readers of one node.
/// Build 139 represents joins as two-source selects and resolves whole-kernel bindings by name.
pub(crate) fn text_program() -> Steps {
    let mut steps = relational_steps();
    steps.extend(text_steps());
    steps
}

fn relational_steps() -> Steps {
    let set = || SetArguments {
        left: 0.into(),
        right: 1.into(),
        written_inputs: StepInputs(vec![0.into(), 1.into()]),
    };
    let group = |keys: &[&str], distinct| {
        Call::GroupCount(GroupCountArguments {
            from: 0.into(),
            keys: names(keys),
            count: name("count"),
            distinct,
        })
    };
    vec![
        one(equals("name", "alpha")),
        one(equals("name", "beta")),
        from(project(&["name"]), 0),
        from(project(&["name"]), 1),
        (union(), vec![node(2), node(3)]),
        (Call::Intersection(set()), vec![node(2), node(4)]),
        (Call::Difference(set()), vec![node(4), node(2)]),
        (anti(&["name"]), vec![relation(), node(1)]),
        from(extend(vec![("seven", number(7))]), 2),
        (
            test_streams::join("name", "name", &[("left", "l", "id"), ("right", "r", "id")]),
            vec![node(0), relation()],
        ),
        (filtered_join(), vec![node(4), relation()]),
        one(group(&["name"], crate::operands::types::CountedRows::Every)),
        one(group(
            &[],
            crate::operands::types::CountedRows::Distinct(name("refinement")),
        )),
        one(Call::GroupDigest(
            crate::operator_catalog::types::GroupDigestArguments {
                from: 0.into(),
                keys: names(&["name"]),
                distinct: name("refinement"),
                digest: name("digest"),
                count: name("count"),
            },
        )),
        one(Call::Closure(
            crate::operator_catalog::types::EdgeArguments {
                edges: 0.into(),
                source: name("id"),
                destination: name("kind"),
                keys: crate::operands::types::EdgeKeys::Unwritten,
            },
        )),
        (
            test_streams::join("id", "id", &[("left", "l", "id"), ("right", "r", "kind")]),
            vec![node(0), node(14)],
        ),
        (
            Call::Axis(crate::operator_catalog::types::AxisArguments {
                from: 0.into(),
                relation: 1.into(),
                domain: 2.into(),
                direction: crate::operands::types::Direction::Parent,
                exists: crate::operands::types::ExistsMark::Unmarked,
            }),
            vec![node(0), relation(), relation()],
        ),
        (
            Call::OrderedDfs(crate::operator_catalog::types::OrderedDfsArguments {
                from: 0.into(),
                root: name("name"),
                edges: 1.into(),
                source: name("name"),
                destination: name("name"),
                order: name("count"),
                edge: name("count"),
                keys: vec![],
                output: name("out"),
            }),
            vec![node(11), node(11)],
        ),
        one(Call::Cycles(
            crate::operator_catalog::types::CyclesArguments {
                edges: 0.into(),
                source: name("id"),
                destination: name("kind"),
            },
        )),
        (equals("kind", "word"), vec![PlanInput::Relation(1.into())]),
    ]
}

fn text_steps() -> Steps {
    let Call::Capture(mut captures) = test_streams::capture() else {
        panic!("expected the registered operator shape")
    };
    captures.pattern = "{x}".to_owned().into();
    captures.captures = names(&["x"]);
    vec![
        one(Call::Capture(captures)),
        one(Call::Rank(crate::operator_catalog::types::RankArguments {
            from: 0.into(),
            column: name("name"),
            sets: PlanConstant::Absent,
            output: name("rank"),
        })),
        one(Call::Replace(
            crate::operator_catalog::types::ReplaceArguments {
                from: 0.into(),
                text: name("name"),
                pattern: "a".to_owned().into(),
                replacement: "b".to_owned().into(),
                output: name("replaced"),
            },
        )),
        (
            Call::OrderedMatch(crate::operator_catalog::types::OrderedMatchArguments {
                left: 0.into(),
                right: 1.into(),
                left_on: names(&["name"]),
                right_on: names(&["name"]),
                left_order: name("id"),
                right_order: name("id"),
                output: vec![],
            }),
            vec![relation(), relation()],
        ),
        one(Call::Words(
            crate::operator_catalog::types::WordsArguments {
                from: 0.into(),
                text: name("name"),
                word: name("word"),
            },
        )),
        one(test_streams::between()),
        one(Call::SourceMatches(
            crate::operator_catalog::types::SourceMatchesArguments {
                from: 0.into(),
                span: name("span"),
                base_line: crate::operands::types::OptionalColumn::Unwritten,
                pattern: "a".to_owned().into(),
                output: name("at"),
                line_output: crate::operands::types::OptionalColumn::Unwritten,
                capture: crate::operands::types::OptionalColumn::Unwritten,
                capture_output: crate::operands::types::OptionalColumn::Unwritten,
                capture_text_output: crate::operands::types::OptionalColumn::Unwritten,
                capture_line_output: crate::operands::types::OptionalColumn::Unwritten,
                capture_texts: vec![],
            },
        )),
        one(Call::RenderSyntax(
            crate::operator_catalog::types::RenderSyntaxArguments {
                from: 0.into(),
                node: name("id"),
                context: "positional-argument".to_owned().into(),
                output: name("rendered"),
            },
        )),
        one(Call::FitsRendered(
            crate::operator_catalog::types::FitsRenderedArguments {
                from: 0.into(),
                texts: names(&["name"]),
                literals: vec![String::new().into(), String::new().into()],
                span: name("span"),
                max_line: 80.into(),
                tab_width: 4.into(),
            },
        )),
        one(Call::SpanBounds(
            crate::operator_catalog::types::SpanBoundsArguments {
                from: 0.into(),
                span: name("span"),
                start_output: name("start"),
                end_output: name("end"),
            },
        )),
    ]
}
/// Physical byte/cell fixtures from the three-row fed case or six-row combined case, with small tree and ordered edges.
pub(crate) fn prepared(
    steps: &Steps,
    spellings: &[&str],
    recorder: Recorder,
) -> Work<
    impl TreeReadServicePort + use<>,
    impl InternServicePort + use<>,
    impl RunServicePort<Store> + use<>,
> {
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let mut dict = fixture_words.layer(&FrozenDictionary::default());
    let mut id = |word: &str| {
        u64::from(u32::from(
            fixture_words.intern(&mut dict, word.as_bytes().into()),
        ))
    };
    let defs = spellings
        .iter()
        .enumerate()
        .map(|(idx, spelling)| {
            let i = u64::try_from(idx).unwrap();
            let w = id(spelling);
            [i, w, w, w, i, 0, 1]
        })
        .collect::<Vec<_>>();
    let shapes = [
        fields(&[
            ("id", CellKind::Node),
            ("kind", CellKind::Symbol),
            ("refinement", CellKind::Symbol),
            ("name", CellKind::Symbol),
            ("owner", CellKind::Node),
            ("file", CellKind::File),
            ("span", CellKind::Span),
        ]),
        fields(&[
            ("id", CellKind::Node),
            ("kind", CellKind::Symbol),
            ("name", CellKind::Symbol),
            ("file", CellKind::File),
            ("span", CellKind::Span),
        ]),
        fields(&[
            ("parent", CellKind::Node),
            ("child", CellKind::Node),
            ("ordinal", CellKind::Number),
            ("field", CellKind::Symbol),
            ("file", CellKind::File),
        ]),
    ];
    let empty = id("");
    let field = id("kind");
    let tree = [
        [0, id("file"), empty, 0, 3],
        [1, id("word"), id("a"), 0, 1],
        [2, id("other"), id("b"), 0, (1_u64 << 32_u32) | 2],
        [3, id("word"), id("c"), 0, (2_u64 << 32_u32) | 3],
    ];
    let edges: Vec<[u64; 5]> = if spellings.len() == 3 {
        vec![
            [0, 1, 0, field, 0],
            [0, 2, 1, field, 0],
            [0, 3, 2, field, 0],
        ]
    } else {
        [
            (1, 2, 0),
            (1, 3, 2),
            (1, 4, 2),
            (1, 5, 1),
            (6, 7, 5),
            (8, 9, 3),
            (8, 10, 3),
            (8, 11, 4),
        ]
        .map(|(parent, child, ordinal)| [parent, child, ordinal, field, 0])
        .to_vec()
    };
    let tables = vec![
        TestTable::from_rows(
            &shapes[0],
            &defs.iter().map(<[_; 7]>::as_slice).collect::<Vec<_>>(),
        ),
        TestTable::from_rows(&shapes[1], &tree.each_ref().map(<[_; 5]>::as_slice)),
        TestTable::from_rows(
            &shapes[2],
            &edges.iter().map(<[_; 5]>::as_slice).collect::<Vec<_>>(),
        ),
    ];
    let refs = steps
        .iter()
        .map(|(call, inputs)| (call, inputs.as_slice()))
        .collect::<Vec<_>>();
    let mut work = test_worker::using_dictionary(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &refs,
        &shapes,
        tables,
        recorder,
        dict,
    )
    .unwrap();
    work.context.bytes = b"abc".to_vec();
    work
}
pub(crate) fn ordered(first: u32, greater: bool, edges: PlanInput<'static>) -> Steps {
    let pred = PlanExpression::Compare(RowComparison {
        comparator: if greater {
            Comparator::Greater
        } else {
            Comparator::Less
        },
        left: Box::new(test_streams::column("ordinal")),
        right: Box::new(test_streams::column("other")),
    });
    vec![
        (
            test_streams::join(
                "parent",
                "parent",
                &[
                    ("parent", "l", "parent"),
                    ("child", "l", "child"),
                    ("ordinal", "l", "ordinal"),
                    ("other", "r", "ordinal"),
                ],
            ),
            vec![edges, edges],
        ),
        from(select(pred), first),
        from(project(&["parent", "child", "ordinal"]), first + 1),
        (
            anti(&["parent", "child", "ordinal"]),
            vec![edges, node(first + 2)],
        ),
    ]
}
