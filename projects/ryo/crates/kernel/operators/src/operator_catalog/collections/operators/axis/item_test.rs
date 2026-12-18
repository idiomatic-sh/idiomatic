//! Walk the actual four-element source tree through the injected file worker.
use crate::cases::Recipe;
use crate::operator_catalog::concepts::operator_bindings;
use crate::test_tables::TestTable;
use crate::{
    compare::types::Comparator, compare::types::ExpressionColumn, compare::types::PlanConstant,
    compare::types::PlanExpression, compare::types::RowComparison, compare::types::SourceAlias,
    operands::types::CountMark, operands::types::Direction, operands::types::ExistsMark,
    operands::types::ProbeMark, operands::types::RowCondition, operands::types::SelectSource,
    operands::types::SelectedColumns, operator_catalog::errors::OperatorFault,
    operator_catalog::interface::OperatorCatalogServicePort as _,
    operator_catalog::types::AxisArguments, operator_catalog::types::OperatorCall,
    operator_catalog::types::OperatorName, operator_catalog::types::ProjectArguments,
    operator_catalog::types::SelectArguments, prepare::types::PlanInput, prepare::types::TreeForm,
    prepare::types::TreeInput, run::types::NativeExtent, run::types::NodeTable,
    run::types::TextCarriage, test_probes, test_worker,
};
use Direction::{
    Ancestor, Child, Descendant, NearestAncestor, NextSibling, Parent, PreviousSibling,
};
use instrumentation::Off;
use ryo_relations::catalog::types::Relation;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

const ORIGIN: &str =
    "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/axis_tree/test.rs";

/// Complete one axis through the native file owner and, when requested, its real consumer projection.
fn file_axis(
    dir: Direction,
    start: usize,
    admitted: &[usize],
    reverse: bool,
) -> (NodeTable<TestTable>, [u32; 4]) {
    let id = Shape::from(vec![ShapeColumn {
        name: "id".to_owned().into(),
        kind: CellKind::Node,
    }]);
    let edges = Shape::from(
        ["parent", "child"]
            .map(|name| ShapeColumn {
                name: name.to_owned().into(),
                kind: CellKind::Node,
            })
            .to_vec(),
    );
    let mut tree = crate::run_factory::empty_tree();
    let ids = test_probes::hierarchy(&mut tree);
    let from = TestTable::from_rows(&id, &[&[u64::from(ids[start])]]);
    let domain = admitted
        .iter()
        .map(|at| [u64::from(ids[*at])])
        .collect::<Vec<_>>();
    let domain = TestTable::from_rows(
        &id,
        &domain.iter().map(<[u64; 1]>::as_slice).collect::<Vec<_>>(),
    );
    let call = OperatorCall::Axis(AxisArguments {
        from: 0.into(),
        relation: 1.into(),
        domain: 2.into(),
        direction: dir,
        exists: ExistsMark::Unmarked,
    });
    let native = TreeInput {
        relation: 1.into(),
        catalog: Relation::SyntaxChild,
        slot: 0.into(),
        form: TreeForm::Edges,
        columns: &[],
    };
    let sources = [
        PlanInput::Hosted(0.into()),
        PlanInput::Tree(native),
        PlanInput::Hosted(2.into()),
    ];
    let projection = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec!["related".to_owned().into(), "id".to_owned().into()],
    });
    let input = [PlanInput::Node(0.into())];
    let mut steps = vec![(&call, sources.as_slice())];
    if reverse {
        steps.push((&projection, input.as_slice()));
    }
    let mut job = test_worker::restore_graph(
        tree,
        crate::kernel_fixture::symbols(Off),
        &steps,
        &[id.clone(), edges, id],
        vec![],
        Off,
    )
    .expect("valid file traversal");
    job.input.hosted = vec![from.clone(), from, domain];
    job.context.bytes = b"abcd".to_vec();

    job.input.extent = NativeExtent::Whole;
    let out = test_worker::execute(&mut job).expect("valid file traversal");
    (out, ids)
}

#[test]
fn axis_tree_succeeds() {
    for (label, dir, start, expected) in [
        (
            "descendants_in_the_tree_are_everything_below",
            Descendant,
            0,
            &[1, 2, 3][..],
        ),
        (
            "the_descendants_of_the_node_at_2_are_the_token_below_it",
            Descendant,
            2,
            &[3][..],
        ),
        ("the_token_at_3_has_no_descendants", Descendant, 3, &[][..]),
        (
            "ancestors_in_the_tree_are_the_parents_up_to_the_root",
            Ancestor,
            3,
            &[0, 2][..],
        ),
        ("the_root_has_no_ancestors", Ancestor, 0, &[][..]),
        (
            "the_nearest_ancestor_in_the_tree_is_the_parent",
            NearestAncestor,
            3,
            &[2][..],
        ),
        (
            "the_parent_and_the_children_in_the_tree",
            Parent,
            3,
            &[2][..],
        ),
        (
            "the_children_of_the_root_are_the_nodes_at_1_and_2",
            Child,
            0,
            &[1, 2][..],
        ),
        ("the_root_has_no_parent", Parent, 0, &[][..]),
        (
            "the_siblings_in_the_tree_are_the_children_beside_under_the_same_parent",
            PreviousSibling,
            2,
            &[1][..],
        ),
        (
            "the_next_sibling_of_the_first_child_is_the_second",
            NextSibling,
            1,
            &[2][..],
        ),
        (
            "the_first_child_has_no_previous_sibling",
            PreviousSibling,
            1,
            &[][..],
        ),
        (
            "the_last_child_has_no_next_sibling",
            NextSibling,
            2,
            &[][..],
        ),
        ("an_only_child_has_no_next_sibling", NextSibling, 3, &[][..]),
        (
            "the_root_has_no_previous_sibling",
            PreviousSibling,
            0,
            &[][..],
        ),
    ] {
        let (out, ids) = file_axis(dir, start, &[0, 1, 2, 3], false);
        let mut found = Vec::new();
        match out {
            NodeTable::Materialized(table) => {
                for row in table.rows_as_words() {
                    let [origin, output] = row.as_slice() else {
                        panic!("the axis appends one related node")
                    };
                    assert_eq!(*origin, u64::from(ids[start]), "{label}");
                    found.push(
                        ids.iter()
                            .position(|at| u64::from(*at) == *output)
                            .expect("original file position"),
                    );
                }
            }
            NodeTable::Empty => {}
            NodeTable::Absent => panic!("axis was not evaluated"),
        }
        found.sort_unstable();
        crate::cases::check(ORIGIN, label, &expected, &found.as_slice());
    }
}

const COMPUTED: &str =
    "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/axis/test.rs";

#[test]
fn axis_succeeds() {
    let mut layouts = Vec::new();
    for reverse in [false, true] {
        let (out, ids) = file_axis(Direction::Deep, 0, &[0, 1, 2, 3], reverse);
        let NodeTable::Materialized(table) = out else {
            panic!("the source has one grandchild")
        };
        layouts.push(
            table
                .rows_as_words()
                .into_iter()
                .map(|row| {
                    row.into_iter()
                        .map(|word| {
                            ids.iter()
                                .position(|id| u64::from(*id) == word)
                                .expect("original node")
                        })
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>(),
        );
    }
    crate::cases::check(
        COMPUTED,
        "a_deep_walk_answers_what_is_below_the_children_with_the_columns_asked",
        &vec![vec![vec![0, 3]], vec![vec![3, 0]]],
        &layouts,
    );
}

#[test]
fn refuses() {
    let axis = OperatorCall::Axis(AxisArguments {
        from: 0.into(),
        relation: 1.into(),
        domain: 2.into(),
        direction: Parent,
        exists: ExistsMark::Unmarked,
    });
    let starts: Shape = Vec::<ShapeColumn>::new().into();
    let catalog = crate::operator_catalog::factory::new(operator_bindings::factory::new(Off), Off);
    let refused = catalog.shape(&axis, &[&starts, &starts]);
    crate::cases::check(
        COMPUTED,
        "a_missing_input_is_refused",
        &Err(OperatorFault::MissingInput),
        &refused,
    );
}

/// Read the native Elements relation and use its actual decoded text in the Select predicate.
#[test]
fn the_selected_element_domain_controls_the_native_walk() {
    let (starts, edges, elements) = walk_shapes();
    let mut outcomes = Vec::new();
    for filter in [true, false] {
        let mut tree = crate::run_factory::empty_tree();
        let ids = test_probes::hierarchy(&mut tree);
        let selected = domain_select(filter);
        let axis = OperatorCall::Axis(AxisArguments {
            from: 0.into(),
            relation: 1.into(),
            domain: 2.into(),
            direction: Descendant,
            exists: ExistsMark::Unmarked,
        });
        let native = |id: u32, catalog, form| {
            PlanInput::Tree(TreeInput {
                relation: id.into(),
                catalog,
                slot: 0.into(),
                form,
                columns: &[],
            })
        };
        let mut work = test_worker::restore_graph(
            tree,
            crate::kernel_fixture::symbols(Off),
            &[
                (
                    &selected,
                    &[native(2, Relation::SyntaxTree, TreeForm::Elements)],
                ),
                (
                    &axis,
                    &[
                        PlanInput::Hosted(0.into()),
                        native(1, Relation::SyntaxChild, TreeForm::Edges),
                        PlanInput::Node(0.into()),
                    ],
                ),
            ],
            &[starts.clone(), edges.clone(), elements.clone()],
            vec![],
            Off,
        )
        .expect("valid filtered tree walk");
        work.input.hosted = vec![TestTable::from_rows(&starts, &[&[u64::from(ids[0])]])];
        work.context.bytes = b"abcd".to_vec();

        work.input.extent = NativeExtent::Whole;
        work.input.grammar_kinds = TestTable::vocabulary([0.into(); 4]);
        work.input.text_policy = vec![
            TextCarriage::Omitted,
            TextCarriage::Omitted,
            TextCarriage::Carries,
            TextCarriage::Omitted,
        ];
        let NodeTable::Materialized(table) = test_worker::execute(&mut work).expect("valid walk")
        else {
            panic!("missing descendant rows");
        };
        let mut positions = table
            .rows_as_words()
            .iter()
            .map(|row| {
                let [from, to] = row.as_slice() else {
                    panic!("two node columns")
                };
                assert_eq!(*from, u64::from(ids[0]));
                ids.iter()
                    .position(|&id| u64::from(id) == *to)
                    .expect("original node")
            })
            .collect::<Vec<_>>();
        positions.sort_unstable();
        outcomes.push(positions);
    }
    crate::cases::check(
        COMPUTED,
        "only_the_elements_a_filter_of_the_domain_admits_answer",
        &vec![vec![3], vec![1, 2, 3]],
        &outcomes,
    );
}

/// The caller either admits every domain element or filters it on its original decoded text.
fn domain_select(filter: bool) -> OperatorCall {
    let text = PlanExpression::Column(ExpressionColumn {
        alias: SourceAlias::Unwritten,
        column: "text".to_owned().into(),
    });
    let condition = if filter {
        RowCondition::Tested(
            PlanExpression::Compare(RowComparison {
                comparator: Comparator::Equal,
                left: Box::new(text),
                right: Box::new(PlanExpression::Literal(PlanConstant::Text(
                    "b".to_owned().into(),
                ))),
            })
            .into(),
        )
    } else {
        RowCondition::Every
    };
    OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            step: 0.into(),
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::All,
        condition,
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    })
}

/// Input, edge and Elements schemas of the real filtered domain walk.
fn walk_shapes() -> (Shape, Shape, Shape) {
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
    let starts = shape(&[("id", CellKind::Node)]);
    let edges = shape(&[("parent", CellKind::Node), ("child", CellKind::Node)]);
    let elements = shape(&[
        ("id", CellKind::Node),
        ("kind", CellKind::Symbol),
        ("text", CellKind::Symbol),
        ("file", CellKind::File),
        ("span", CellKind::Span),
    ]);
    (starts, edges, elements)
}

#[test]
fn domain_physical_plan_collections_kernels_directed_walk_item_test_succeeds() {
    crate::cases::check(
        "crates/ryo/crates/operators/src/domain/physical_plan/collections/kernels/directed_walk/item_test.rs",
        "a_union_does_not_run_it",
        &Ok(false),
        &crate::test_dispatch::union_entered("operators.kernel.axis"),
    );
}
#[cfg(test)]
mod graph;

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &crate::cases::operator_calls(),
        operator_sample!(Axis, super::factory::new),
        OperatorName::Axis,
        &[0, 1, 2],
        crate::cases::appended(&[("related", CellKind::Node)]),
        Recipe::Read,
    );
}
