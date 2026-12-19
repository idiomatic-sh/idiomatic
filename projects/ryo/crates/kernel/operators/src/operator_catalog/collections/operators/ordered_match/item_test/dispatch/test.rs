//! Observe the original positive and negative physical dispatch through the injected recorder.
#![cfg(test)]
use crate::test_tables::TestTable;
use crate::{
    operands::types::OutputColumn, operands::types::Side, operator_catalog::errors::OperatorFault,
    operator_catalog::types::OperatorCall, operator_catalog::types::OrderedMatchArguments,
    operator_catalog::types::ProjectArguments, prepare::types::PlanInput, run::types::NodeTable,
    test_worker,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

const SOURCE: &str = "crates/ryo/crates/operators/src/domain/physical_plan/collections/kernels/ordered_match/item_test.rs";

pub(in crate::operator_catalog::collections::operators::ordered_match::item_test) fn check()
-> Result<(), OperatorFault> {
    let shape: Shape = ["key", "order"]
        .map(|name| ShapeColumn {
            name: name.to_owned().into(),
            kind: CellKind::Number,
        })
        .to_vec()
        .into();
    let key = || "key".to_owned().into();
    let order = || "order".to_owned().into();
    let matched = OperatorCall::OrderedMatch(OrderedMatchArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec![key()],
        right_on: vec![key()],
        left_order: order(),
        right_order: order(),
        output: vec![OutputColumn {
            name: "result".to_owned().into(),
            side: Side::Right,
            column: order(),
        }],
    });
    let projected = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec![order()],
    });
    for (label, call, sources, expected, entered) in [
        (
            "an_ordered_match_runs_it",
            matched,
            vec![PlanInput::Relation(0.into()), PlanInput::Relation(1.into())],
            vec![vec![7]],
            true,
        ),
        (
            "a_projection_does_not_run_it",
            projected,
            vec![PlanInput::Relation(0.into())],
            vec![vec![3]],
            false,
        ),
    ] {
        let recorder = Recorder::default();
        let available = [
            TestTable::from_rows(&shape, &[&[1, 3]]),
            TestTable::from_rows(&shape, &[&[1, 7]]),
        ];
        let shapes = vec![shape.clone(); sources.len()];
        let tables = available.into_iter().take(sources.len()).collect();
        let mut work = test_worker::restore(
            crate::run_factory::empty_tree(),
            crate::kernel_fixture::symbols(Off),
            &call,
            sources,
            &shapes,
            tables,
            recorder.clone(),
        )?;
        let NodeTable::Materialized(result) = test_worker::execute(&mut work)? else {
            return Err(OperatorFault::NotRun);
        };
        assert_eq!(result.rows_as_words(), expected);
        let snapshot = recorder
            .snapshot()
            .expect("worker closed each instrumentation span");
        let thread = snapshot
            .threads
            .get(&std::thread::current().id())
            .expect("observed worker thread");
        crate::cases::check(
            SOURCE,
            label,
            &entered,
            &thread.points.contains_key("operators.kernel.ordered-match"),
        );
    }
    Ok(())
}
