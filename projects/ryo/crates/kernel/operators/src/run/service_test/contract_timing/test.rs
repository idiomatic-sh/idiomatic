//! Static field refusals and run-time short-circuits meet real supplied populations.
#![cfg(test)]
use crate::operator_catalog::concepts::operator_bindings;
use crate::prepare::types::PreparedNode;
use crate::run::interface::RunServicePort;
use crate::test_tables::Store;
use crate::test_tables::TestTable;
use crate::test_worker::Work;
use crate::{
    operands::types::Direction, operands::types::ExistsMark,
    operator_catalog::errors::NoColumnNamedFault, operator_catalog::errors::OperatorFault,
    operator_catalog::interface::OperatorCatalogServicePort as _,
    operator_catalog::types::AxisArguments, operator_catalog::types::OperatorCall,
    operator_catalog::types::OperatorName, prepare::types::Gate, prepare::types::InputSet,
    prepare::types::PlanInput, test_operations, test_streams, test_worker,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::collections::HashSet;

const SOURCE: &str = "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/contract_timing/test.rs";
type Answer = Result<(Vec<CellKind>, Vec<Vec<u64>>), OperatorFault>;
fn fields(columns: &[(&str, CellKind)]) -> Shape {
    columns
        .iter()
        .map(|&(name, kind)| ShapeColumn {
            name: name.to_owned().into(),
            kind,
        })
        .collect::<Vec<_>>()
        .into()
}
fn function() -> Shape {
    fields(&[
        ("node", CellKind::Node),
        ("name", CellKind::Symbol),
        ("file", CellKind::File),
        ("span", CellKind::Span),
    ])
}
fn evaluate(
    work: Result<
        Work<impl TreeReadServicePort, impl InternServicePort, impl RunServicePort<Store>>,
        OperatorFault,
    >,
) -> Answer {
    let mut work = work?;
    let kinds = PreparedNode::from((&work.plan, work.node))
        .shape
        .as_ref()
        .iter()
        .map(|column| column.kind)
        .collect();
    let node = u32::from(work.node);
    Ok((kinds, test_streams::output(&mut work, node)?))
}
fn projected(name: &str, short: bool) -> Answer {
    let shape = function();
    let source = if short {
        let physical = fields(&[
            ("node", CellKind::Node),
            ("name", CellKind::Symbol),
            ("file", CellKind::File),
        ]);
        TestTable::from_rows(&physical, &[&[1, 0, 0], &[2, 0, 0]])
    } else {
        TestTable::from_rows(&shape, &[&[1, 0, 0, 0], &[2, 0, 0, 0]])
    };
    evaluate(test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &test_streams::project(&[name]),
        [PlanInput::Relation(0.into())],
        &[shape],
        vec![source],
        Off,
    ))
}
fn no_column(name: &str, shape: Shape) -> OperatorFault {
    OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
        name: name.to_owned().into(),
        shape,
    }))
}
fn walked(
    direction: Direction,
    root_column: &str,
    empty_roots: bool,
    empty_domain: bool,
) -> Answer {
    let roots = fields(&[("id", CellKind::Node)]);
    let edges = fields(&[("parent", CellKind::Node), ("child", CellKind::Node)]);
    let domain = roots.clone();
    let file = 17_u64 << 32_u32;
    let origin = [file | 1];
    let child = [file | 2];
    let link = [origin[0], child[0]];
    let first = [origin.as_slice()];
    let last = [child.as_slice()];
    let tables = vec![
        TestTable::from_rows(&roots, if empty_roots { &[] } else { &first }),
        TestTable::from_rows(&edges, &[&link]),
        TestTable::from_rows(&domain, if empty_domain { &[] } else { &last }),
    ];
    let axis = OperatorCall::Axis(AxisArguments {
        from: 0.into(),
        relation: 1.into(),
        domain: 2.into(),
        direction,
        exists: ExistsMark::Unmarked,
    });
    // Authored positional field requests on Axis moved to the input projection in the named DSL.
    let result = evaluate(test_worker::restore_graph(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[
            (
                &test_streams::project(&[root_column]),
                &[PlanInput::Relation(0.into())],
            ),
            (
                &axis,
                &[
                    PlanInput::Node(0.into()),
                    PlanInput::Relation(1.into()),
                    PlanInput::Relation(2.into()),
                ],
            ),
        ],
        &[roots, edges, domain],
        tables,
        Off,
    ));
    result.map(|(kinds, rows)| {
        (
            kinds,
            rows.iter()
                .map(|row| row.iter().map(|word| word & u64::from(u32::MAX)).collect())
                .collect(),
        )
    })
}
#[test]
fn succeeds() {
    let check =
        |name, actual: Answer, expected| crate::cases::check(SOURCE, name, &Ok(expected), &actual);
    check(
        "a_valid_projection_answers_both_function_nodes",
        projected("node", false),
        (vec![CellKind::Node], vec![vec![1], vec![2]]),
    );
    for (label, direction, empty_roots, empty_domain, rows) in [
        (
            "empty_axis_roots_do_not_acquire_unsupported_walk",
            Direction::Deep,
            true,
            false,
            vec![],
        ),
        (
            "a_supported_child_walk_answers_its_one_edge",
            Direction::Child,
            false,
            false,
            vec![vec![1, 2]],
        ),
        (
            "empty_computed_axis_domain_keeps_shortcut_after_metadata_check",
            Direction::Deep,
            false,
            true,
            vec![],
        ),
    ] {
        check(
            label,
            walked(direction, "id", empty_roots, empty_domain),
            (vec![CellKind::Node, CellKind::Node], rows),
        );
    }
}
#[test]
fn refuses() {
    for (label, short) in [
        (
            "static_project_column_error_precedes_malformed_population",
            false,
        ),
        (
            "a_static_project_column_error_precedes_a_malformed_population",
            true,
        ),
    ] {
        crate::cases::check(
            SOURCE,
            label,
            &Err(no_column("99", function())),
            &projected("99", short),
        );
    }
    assert_eq!(
        projected("node", true),
        Err(OperatorFault::ShapeMismatch),
        "a valid field reaches and refuses the short provider"
    );
    for (label, empty_roots, empty_domain) in [
        (
            "root_id_metadata_is_checked_before_the_empty_root_gate",
            true,
            false,
        ),
        (
            "an_empty_domain_still_refuses_a_missing_root_id",
            false,
            true,
        ),
    ] {
        crate::cases::check(
            SOURCE,
            label,
            &Err(no_column("99", fields(&[("id", CellKind::Node)]))),
            &walked(Direction::Deep, "99", empty_roots, empty_domain),
        );
    }
    crate::cases::check(
        SOURCE,
        "a_nonempty_unsupported_walk_is_not_a_no_op",
        &Err(OperatorFault::WrongOperation),
        &walked(Direction::Deep, "id", false, false),
    );
}

const ADMISSION: &str = "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/admission_order_precedence/test.rs";

#[test]
fn stored_prefix_admission() -> Result<(), OperatorFault> {
    let shape = function();
    for (column, expected, fills) in [
        ("node", Ok(vec![vec![1]]), 1_u64),
        ("99", Err(no_column("99", shape.clone())), 0),
    ] {
        let store = TestTable::from_rows(&shape, &[&[1, 0, 0, 0]]);
        let observe = Recorder::default();
        let mut work = test_worker::restore(
            crate::run_factory::empty_tree(),
            crate::kernel_fixture::symbols(Off),
            &test_streams::project(&[column]),
            [PlanInput::Relation(0.into())],
            std::slice::from_ref(&shape),
            vec![store],
            observe.clone(),
        )?;
        let actual = test_streams::output(&mut work, 0);
        assert_eq!(actual, expected);
        let snapshot = observe.snapshot().unwrap();
        let count = snapshot.threads[&std::thread::current().id()]
            .points
            .get("operators.fill")
            .map_or(0, |point| point.calls);
        crate::cases::check(
            ADMISSION,
            if column == "node" {
                "readable_stored_prefix_preserves_schema_precedence_and_actual_rows"
            } else {
                "a_stored_prefix_layout_refusal_commits_no_provider_reread"
            },
            &fills,
            &count,
        );
    }
    Ok(())
}

#[test]
fn registered_admission() -> Result<(), OperatorFault> {
    let catalog = crate::operator_catalog::factory::new(operator_bindings::factory::new(Off), Off);
    let mut checked = HashSet::new();
    for call in test_operations::calls() {
        let name = catalog.name(&call);
        let work = test_operations::workload(name, 2, Off)?;
        let gate = &PreparedNode::from((&work.plan, work.node)).summary.gate;
        let ids = |set: &InputSet| set.0.iter().copied().map(usize::from).collect::<Vec<_>>();
        match (name, gate) {
            (OperatorName::Rows, Gate::Always) => {}
            (OperatorName::Union, Gate::AnyOf(set))
            | (
                OperatorName::AsOf | OperatorName::OrderedMatch | OperatorName::Intersection,
                Gate::AllOf(set),
            ) => assert_eq!(ids(set), [0, 1]),
            (_, Gate::AllOf(set)) => assert_eq!(ids(set), [0], "{name:?}"),
            _ => panic!("unexpected input policy for {name:?}: {gate:?}"),
        }
        assert!(checked.insert(name));
    }
    assert!(checked.contains(&OperatorName::Base));
    // Authored joins lower into Select; its two-source recipe requires both sources.
    let join = crate::test_probes::both();
    let mut worker = crate::test_probes::indexed_worker(
        &vec![(
            join,
            vec![PlanInput::Relation(0.into()), PlanInput::Relation(1.into())],
        )],
        crate::test_probes::FILES[0],
        true,
    );
    assert!(
        matches!(&PreparedNode::from((&worker.plan, worker.node)).summary.gate,Gate::AllOf(set) if set.0.len()==2)
    );
    assert_eq!(test_streams::output(&mut worker, 0)?.len(), 6);
    crate::cases::check(
        ADMISSION,
        "every_registered_kind_has_an_explicit_independent_preflight_policy",
        &34,
        &checked.len(),
    );
    Ok(())
}
