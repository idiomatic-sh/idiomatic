//! Original ordering rules exercised through a prepared graph and its injected table store.
use crate::cases::Recipe;
use crate::test_tables::TestTable;
use crate::{
    operands::types::OrderComparison, operands::types::OrderKind, operands::types::SortDirection,
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorCall,
    operator_catalog::types::OperatorName, operator_catalog::types::OrderArguments,
    prepare::types::PlanInput, run::types::NodeTable, test_worker,
};
use SortDirection::{Ascending, Descending};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

/// Assert original input order as well as every added rank and step.
fn check_order(
    dictionary: Dictionary,
    value_kind: CellKind,
    by: impl IntoIterator<Item = (OrderKind, SortDirection)>,
    rows: &[[u64; 3]],
    ranks_and_steps: &[[u64; 2]],
) -> Result<(), OperatorFault> {
    let shape = Shape::from(
        [
            ("group", CellKind::Number),
            ("position", CellKind::Number),
            ("value", value_kind),
        ]
        .map(|(name, kind)| ShapeColumn {
            name: name.to_owned().into(),
            kind,
        })
        .to_vec(),
    );
    let table = TestTable::from_rows(
        &shape,
        &rows.iter().map(<[_; 3]>::as_slice).collect::<Vec<_>>(),
    );
    let order = OperatorCall::Order(OrderArguments {
        from: 0.into(),
        keys: vec!["group".to_owned().into()],
        by: by
            .into_iter()
            .map(|(kind, direction)| OrderComparison {
                column: "value".to_owned().into(),
                kind,
                direction,
            })
            .collect(),
        position: "position".to_owned().into(),
        rank: "rank".to_owned().into(),
        step: "step".to_owned().into(),
    });
    let mut work = test_worker::using_dictionary(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[(&order, &[PlanInput::Relation(0.into())])],
        &[shape],
        vec![table],
        Off,
        dictionary,
    )?;
    let NodeTable::Materialized(result) = test_worker::execute(&mut work)? else {
        return Err(OperatorFault::NotRun);
    };
    let expected: Vec<_> = rows
        .iter()
        .zip(ranks_and_steps)
        .map(|([group, pos, value], [rank, step])| vec![*group, *pos, *value, *rank, *step])
        .collect();
    assert_eq!(result.rows_as_words(), expected);
    Ok(())
}

#[test]
fn ranks_stably_by_signed_value_and_measures_change_in_position_order() -> Result<(), OperatorFault>
{
    let rows = [
        [0, 2, 2],
        [1, 0, 5],
        [0, 0, 2],
        [0, 1, u64::MAX],
        [1, 1, (-2_i64).cast_unsigned()],
    ];
    check_order(
        crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default()),
        CellKind::Number,
        [(OrderKind::Number, Ascending)],
        &rows,
        &[[2, 2], [1, 2], [1, 2], [0, 0], [0, 0]],
    )?;
    check_order(
        crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default()),
        CellKind::Number,
        [],
        &rows,
        &[[2, 1], [0, 2], [0, 2], [1, 1], [1, 1]],
    )
}

#[test]
fn text_natural_and_folded_comparisons_retain_distinct_tie_rules() -> Result<(), OperatorFault> {
    let fixture_words = crate::kernel_fixture::symbols(Off);
    for (mode, direction, expected) in [
        (OrderKind::Text, Ascending, [[2, 2], [0, 0], [3, 2], [1, 0]]),
        (
            OrderKind::Natural,
            Ascending,
            [[3, 2], [0, 0], [2, 2], [1, 0]],
        ),
        (
            OrderKind::NaturalFolded,
            Ascending,
            [[3, 2], [1, 0], [2, 2], [0, 0]],
        ),
        (
            OrderKind::NaturalFolded,
            Descending,
            [[0, 2], [2, 2], [1, 0], [3, 2]],
        ),
    ] {
        let mut dictionary = fixture_words.layer(&FrozenDictionary::default());
        let rows = ["a10", "A2", "a2", "a02"]
            .into_iter()
            .zip(0_u64..)
            .map(|(word, pos)| {
                [
                    0,
                    pos,
                    u64::from(u32::from(
                        fixture_words.intern(&mut dictionary, word.as_bytes().into()),
                    )),
                ]
            })
            .collect::<Vec<_>>();
        check_order(
            dictionary,
            CellKind::Symbol,
            [(mode, direction)],
            &rows,
            &expected,
        )?;
    }
    Ok(())
}

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &crate::cases::operator_calls(),
        operator_sample!(Order, super::factory::new),
        OperatorName::Order,
        &[0],
        crate::cases::appended(&[("rank", CellKind::Number), ("step", CellKind::Number)]),
        Recipe::Read,
    );
}
