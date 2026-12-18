//! Historical span starts matched against the same relation in two separate branches.
#![cfg(test)]
use crate::test_tables::TestTable;
use crate::{
    operands::types::OutputColumn, operands::types::Side,
    operator_catalog::errors::NoColumnNamedFault, operator_catalog::errors::OperatorFault,
    operator_catalog::types::OperatorCall, operator_catalog::types::OrderedMatchArguments,
    operator_catalog::types::SpanBoundsArguments, prepare::types::PlanInput, run::types::NodeTable,
    test_worker,
};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ColumnName, ShapeColumn};

const SOURCE: &str =
    "crates/ryo/crates/operators/src/inbound/use_cases/run/use_case_test/ordered_match/test.rs";

fn name(value: &str) -> ColumnName {
    value.to_owned().into()
}

fn match_spans(orders: &[u32], right_output: &str) -> Result<Vec<Vec<u64>>, OperatorFault> {
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let shape = Shape::from(vec![
        ShapeColumn {
            name: name("word"),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: name("place"),
            kind: CellKind::Span,
        },
    ]);
    let mut dictionary = fixture_words.layer(&FrozenDictionary::default());
    let key = u64::from(u32::from(
        fixture_words.intern(&mut dictionary, b"k".as_slice().into()),
    ));
    let words = orders
        .iter()
        .map(|&order| {
            let offset = u64::from(order);
            [key, (offset << u32::BITS) | offset]
        })
        .collect::<Vec<_>>();
    let table = TestTable::from_rows(
        &shape,
        &words.iter().map(<[u64; 2]>::as_slice).collect::<Vec<_>>(),
    );
    let bounds = OperatorCall::SpanBounds(SpanBoundsArguments {
        from: 0.into(),
        span: name("place"),
        start_output: name("start"),
        end_output: name("end"),
    });
    let matched = OperatorCall::OrderedMatch(OrderedMatchArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec![name("word")],
        right_on: vec![name("word")],
        left_order: name("start"),
        right_order: name("start"),
        output: vec![
            OutputColumn {
                name: name("left"),
                side: Side::Left,
                column: name("start"),
            },
            OutputColumn {
                name: name("right"),
                side: Side::Right,
                column: name(right_output),
            },
        ],
    });
    let relation = [PlanInput::Relation(0.into())];
    let branches = [PlanInput::Node(0.into()), PlanInput::Node(1.into())];
    let mut work = test_worker::using_dictionary(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[
            (&bounds, &relation),
            (&bounds, &relation),
            (&matched, &branches),
        ],
        &[shape],
        vec![table],
        Off,
        dictionary,
    )?;
    let NodeTable::Materialized(result) = test_worker::execute(&mut work)? else {
        return Err(OperatorFault::NotRun);
    };
    Ok(result.rows_as_words())
}

#[test]
fn succeeds() {
    for (label, orders, column, expected) in [
        (
            "ordered_match_pairs_first_in_first_out",
            &[3, 1, 2][..],
            "start",
            Ok(vec![vec![1, 2], vec![2, 3]]),
        ),
        (
            "ordered_match_refuses_a_duplicate_order",
            &[1, 1][..],
            "start",
            Err(OperatorFault::DuplicateOrder),
        ),
        (
            "missing_projection_column_fails_before_delivery",
            &[3, 1, 2][..],
            "column-99",
            Err(OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
                name: name("column-99"),
                shape: Shape::from(vec![
                    ShapeColumn {
                        name: name("word"),
                        kind: CellKind::Symbol,
                    },
                    ShapeColumn {
                        name: name("place"),
                        kind: CellKind::Span,
                    },
                    ShapeColumn {
                        name: name("start"),
                        kind: CellKind::Number,
                    },
                    ShapeColumn {
                        name: name("end"),
                        kind: CellKind::Number,
                    },
                ]),
            }))),
        ),
    ] {
        crate::cases::check(SOURCE, label, &expected, &match_spans(orders, column));
    }
}
