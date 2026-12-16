//! Original two-provider delivery order observed through the running file worker.
#![cfg(test)]
use crate::file_run::{factory as file_run, interface::FileRunServicePort as _};
use crate::run::concepts::frame_storage::interface::FrameStorageServicePort as _;
use crate::run::interface::RunServicePort as _;
use crate::stops::types::StopAnswer;
use crate::test_observed::{Observed, Supply};
use crate::test_tables::TestTable;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::{
    operands::types::StepInputs, operator_catalog::errors::OperatorFault,
    operator_catalog::types::AntijoinArguments, operator_catalog::types::OperatorCall,
    operator_catalog::types::SetArguments, operator_catalog::types::UnionArguments,
    prepare::types::PlanInput, run::types::NodeTable, test_streams,
};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use std::cell::{Cell, RefCell};

const SOURCE: &str =
    "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/provider/test.rs";
fn declared(fields: &[(&str, CellKind)]) -> Shape {
    fields
        .iter()
        .map(|&(name, kind)| ShapeColumn {
            name: name.to_owned().into(),
            kind,
        })
        .collect::<Vec<_>>()
        .into()
}
fn observe(
    call: &OperatorCall,
    supply: Supply,
) -> (Result<Vec<Vec<u64>>, OperatorFault>, Vec<u32>) {
    let function = declared(&[
        ("node", CellKind::Node),
        ("name", CellKind::Symbol),
        ("file", CellKind::File),
        ("span", CellKind::Span),
    ]);
    let comment = declared(&[
        ("node", CellKind::Node),
        ("text", CellKind::Symbol),
        ("file", CellKind::File),
        ("span", CellKind::Span),
        ("line", CellKind::Number),
    ]);
    let tables = vec![
        TestTable::from_rows(&function, &[&[1, 0, 0, 1]]),
        TestTable::from_rows(&comment, &[]),
    ];
    let kept = test_streams::project(&["file"]);
    let mut work = crate::test_worker::restore_graph(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[
            (&kept, &[PlanInput::Relation(0.into())]),
            (&kept, &[PlanInput::Relation(1.into())]),
            (
                call,
                &[PlanInput::Node(0.into()), PlanInput::Node(1.into())],
            ),
        ],
        &[function, comment],
        tables,
        Off,
    )
    .unwrap();
    let mut observed = Observed {
        input: &mut work.input,
        reads: RefCell::default(),
        fills: Vec::new(),
        external: Cell::default(),
        supply,
    };
    let outcome = file_run::new(&mut work.worker, &mut observed, &mut work.context)
        .run(&work.plan, work.node);
    let outcome = outcome.map(|()| match work.worker.table(work.node) {
        NodeTable::Materialized(table) => table.rows_as_words(),
        NodeTable::Empty => Vec::new(),
        NodeTable::Absent => panic!("requested output was never made"),
    });
    assert_eq!(
        observed.external.get(),
        0,
        "no hosted provider in this program"
    );
    (outcome, observed.reads.take())
}

#[test]
fn succeeds() {
    let union = OperatorCall::Union(UnionArguments {
        left: 0.into(),
        right: 1.into(),
        extra: Vec::new(),
    });
    crate::cases::check(
        SOURCE,
        "union_over_two_available_providers_publishes",
        &(Ok(vec![vec![0]]), vec![0, 1]),
        &observe(&union, Supply::All),
    );
}
#[test]
fn refuses() {
    let set = SetArguments {
        left: 0.into(),
        right: 1.into(),
        written_inputs: StepInputs(vec![0.into(), 1.into()]),
    };
    let anti = OperatorCall::Antijoin(AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["file".to_owned().into()],
        right_on: vec!["file".to_owned().into()],
    });
    for (label, call, failed, history) in [
        (
            "union_requires_rhs_after_successful_lhs",
            OperatorCall::Union(UnionArguments {
                left: 0.into(),
                right: 1.into(),
                extra: Vec::new(),
            }),
            1,
            vec![0, 1],
        ),
        (
            "intersection_requires_rhs_after_successful_lhs",
            OperatorCall::Intersection(set.clone()),
            1,
            vec![0, 1],
        ),
        (
            "difference_requires_rhs_after_successful_lhs",
            OperatorCall::Difference(set),
            1,
            vec![0, 1],
        ),
        (
            "antijoin_requires_rhs_after_successful_lhs",
            anti.clone(),
            1,
            vec![0, 1],
        ),
        (
            "antijoin_first_provider_failure_prevents_rhs_demand",
            anti,
            0,
            vec![0],
        ),
    ] {
        crate::cases::check(
            SOURCE,
            label,
            &(Err(OperatorFault::NotRun), history),
            &observe(&call, Supply::Refuse(failed.into())),
        );
    }
}

/// Provider fill and lending the resulting table are separate calls. A successful fill
/// survives a later refusal or malformed loan until the worker ends this file.
#[test]
fn fill_survives_lending_and_width_errors() -> Result<(), OperatorFault> {
    let relation = 0.into();
    let shape = declared(&[
        ("node", CellKind::Node),
        ("name", CellKind::Symbol),
        ("file", CellKind::File),
        ("span", CellKind::Span),
    ]);
    let valid = TestTable::from_rows(&shape, &[&[1, 0, 0, 1]]);
    let short = TestTable::from_rows(&declared(&[("node", CellKind::Node)]), &[&[1]]);
    let mut work = crate::test_worker::restore_graph(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[(
            &test_streams::project(&["file"]),
            &[PlanInput::Relation(relation)],
        )],
        &[shape],
        vec![short],
        Off,
    )?;
    let mut observed = Observed {
        input: &mut work.input,
        reads: RefCell::default(),
        fills: Vec::new(),
        supply: Supply::Refuse(relation),
        external: Cell::default(),
    };
    assert_eq!(
        file_run::new(&mut work.worker, &mut observed, &mut work.context)
            .run(&work.plan, work.node)
            .unwrap_err(),
        OperatorFault::NotRun
    );
    observed.supply = Supply::All;
    assert_eq!(
        file_run::new(&mut work.worker, &mut observed, &mut work.context)
            .run(&work.plan, work.node)
            .unwrap_err(),
        OperatorFault::ShapeMismatch
    );
    observed.input.tables = vec![valid];
    file_run::new(&mut work.worker, &mut observed, &mut work.context).run(&work.plan, work.node)?;
    let NodeTable::Materialized(answer) = work.worker.table(work.node) else {
        panic!("the same fill must still supply the repaired table");
    };
    assert_eq!(answer.rows_as_words(), [[0]]);
    assert_eq!(observed.fills, [0]);
    work.worker.ended();
    file_run::new(&mut work.worker, &mut observed, &mut work.context).run(&work.plan, work.node)?;
    assert_eq!(observed.fills, [0, 0]);
    Ok(())
}

#[test]
fn provider_writes_through_the_scoped_port_and_recomputes_empty_fills() -> Result<(), OperatorFault>
{
    let relation = 0.into();
    let shape = declared(&[("length", CellKind::Number)]);
    let stale = TestTable::from_rows(&shape, &[&[99]]);
    let mut work = crate::test_worker::restore_graph(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[(
            &test_streams::project(&["length"]),
            &[PlanInput::Relation(relation)],
        )],
        std::slice::from_ref(&shape),
        vec![stale],
        Off,
    )?;
    let id = work
        .context
        .dictionaries
        .intern(&mut work.context.dictionary, b"borrowed".as_slice().into());
    let mut observed = Observed {
        input: &mut work.input,
        reads: RefCell::default(),
        fills: Vec::new(),
        supply: Supply::WriteLengths {
            shape: shape.clone(),
            words: vec![id],
        },
        external: Cell::default(),
    };
    file_run::new(&mut work.worker, &mut observed, &mut work.context).run(&work.plan, work.node)?;
    let NodeTable::Materialized(answer) = work.worker.table(work.node) else {
        panic!("the worker must read the provider's newly written table");
    };
    assert_eq!(answer.rows_as_words(), [[8]]);
    assert_eq!(work.worker.frame().scratch.empty_fills_mask.0 & 1, 0);
    work.worker.ended();
    observed.supply = Supply::WriteLengths {
        shape,
        words: Vec::new(),
    };
    file_run::new(&mut work.worker, &mut observed, &mut work.context).run(&work.plan, work.node)?;
    assert_eq!(observed.fills, [0, 0]);
    assert_eq!(work.worker.frame().scratch.empty_fills_mask.0 & 1, 1);
    assert_eq!(
        observed.input.tables[0].rows_as_words(),
        Vec::<Vec<u64>>::new()
    );
    Ok(())
}

#[test]
fn empty_loan_after_refusal_invalidates_the_file_memo_without_refilling()
-> Result<(), OperatorFault> {
    let relation = 0.into();
    let shape = declared(&[("file", CellKind::File)]);
    let empty = TestTable::from_rows(&shape, &[]);
    let mut work = crate::test_worker::restore_graph(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[(
            &OperatorCall::Base(relation),
            &[PlanInput::Relation(relation)],
        )],
        &[shape],
        vec![empty],
        Off,
    )?;
    let mut observed = Observed {
        input: &mut work.input,
        reads: RefCell::default(),
        fills: Vec::new(),
        supply: Supply::Refuse(relation),
        external: Cell::default(),
    };
    assert_eq!(
        file_run::new(&mut work.worker, &mut observed, &mut work.context)
            .stopped(&work.plan, work.node),
        StopAnswer::Proceed
    );
    assert_eq!(
        file_run::new(&mut work.worker, &mut observed, &mut work.context)
            .run(&work.plan, work.node)
            .unwrap_err(),
        OperatorFault::NotRun
    );
    assert_eq!(work.worker.frame().scratch.empty_fills_mask.0, 0);
    assert_eq!(work.worker.frame().scratch.pending_loans, [relation]);
    assert_eq!(observed.fills, [0]);
    observed.supply = Supply::All;
    file_run::new(&mut work.worker, &mut observed, &mut work.context).run(&work.plan, work.node)?;
    assert_eq!(observed.fills, [0]);
    assert_eq!(work.worker.frame().scratch.pending_loans.len(), 0);
    assert_eq!(work.worker.frame().scratch.empty_fills_mask.0, 1);
    let frame = work.worker.frame_mut();
    // Remove only the table. The original Proceed must still be cached so the
    // stop check can only discover emptiness by invalidating that decision.
    frame
        .store
        .release_frame_slot(&mut frame.scratch, work.node);
    let cached = frame.scratch.known[0];
    assert_eq!(cached.epoch, frame.scratch.known_epoch);
    assert_eq!(cached.answer, StopAnswer::Proceed);
    assert_eq!(cached.seen_empty_mask.0, 0);
    assert!(matches!(work.worker.table(work.node), NodeTable::Absent));
    assert_eq!(
        file_run::new(&mut work.worker, &mut observed, &mut work.context)
            .stopped(&work.plan, work.node),
        StopAnswer::Empty
    );
    assert_eq!(observed.fills, [0]);
    Ok(())
}
