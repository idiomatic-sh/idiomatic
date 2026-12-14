//! Literal rows retain dictionary identity, declared column order and zero-width multiplicity.
use crate::operator_catalog::collections::operators::interface::OperatorsItem as _;
use crate::operator_catalog::types::{RowsArguments, SharedRows};
use crate::test_worker;
use crate::{ConstantRow, NodeTable, OperatorCall, OperatorFault, Resources as _};
use instrumentation::Off;
use ryo_symbols::{Dictionaries as _, DictionaryFactory};
use ryo_symbols::{Lookup as _, TextLookup};

fn literals(names: &[&str], rows: &[&[&str]]) -> SharedRows {
    RowsArguments {
        columns: names.iter().map(|name| (*name).to_owned().into()).collect(),
        rows: rows
            .iter()
            .map(|cells| ConstantRow {
                cells: cells.iter().map(|cell| (*cell).to_owned().into()).collect(),
            })
            .collect(),
    }
    .into()
}

#[test]
fn literal_width_before_intern() {
    let arguments = literals(&["one", "two"], &[&["old", "again"], &["wrong"]]);
    let mut symbols = DictionaryFactory::new(Off).layer(&ryo_symbols::FrozenDictionary::default());
    let result = super::factory::new(&arguments).prepare(&[], &mut symbols);
    assert!(matches!(result, Err(OperatorFault::LiteralRowWidth)));
    assert_eq!(
        OperatorFault::LiteralRowWidth.to_string(),
        "literal row width"
    );
    assert!(matches!(
        symbols.find(b"old".as_slice().into()),
        TextLookup::Found(_)
    ));
    assert!(matches!(
        symbols.find(b"again".as_slice().into()),
        TextLookup::Found(_)
    ));
    assert_eq!(
        symbols.find(b"wrong".as_slice().into()),
        TextLookup::Missing
    );
}

#[test]
fn literal_rows_lend_ordered_symbol_identities_to_the_store() -> Result<(), OperatorFault> {
    let arguments = literals(
        &["path", "resource"],
        &[
            &["a::Parse", "languages"],
            &["b::Lint", "linter"],
            &["a::Parse", "languages"],
        ],
    );
    let call = OperatorCall::Rows(arguments);
    let mut work = test_worker::restore(&call, [], &[], Vec::new(), Off)?;
    let NodeTable::Materialized(table) = test_worker::execute(&mut work)? else {
        return Err(OperatorFault::NotRun);
    };
    assert!(table.names().eq(["path", "resource"]));
    let symbols = work.context.symbols();
    let id = |word: &[u8]| match symbols.find(word.into()) {
        TextLookup::Found(id) => Ok(u64::from(u32::from(id))),
        TextLookup::Missing => Err(OperatorFault::Unbound),
    };
    let first = vec![id(b"a::Parse")?, id(b"languages")?];
    let second = vec![id(b"b::Lint")?, id(b"linter")?];
    assert_eq!(table.rows_as_words(), [first.clone(), second, first]);
    Ok(())
}

#[test]
fn zero_width_literal_rows_still_count_as_rows() -> Result<(), OperatorFault> {
    let call = OperatorCall::Rows(literals(&[], &[&[], &[]]));
    let mut work = test_worker::restore(&call, [], &[], Vec::new(), Off)?;
    let NodeTable::Materialized(table) = test_worker::execute(&mut work)? else {
        return Err(OperatorFault::NotRun);
    };
    assert_eq!(table.rows_as_words(), [Vec::<u64>::new(), Vec::new()]);
    Ok(())
}

const ARCHIVED_ROWS: &str =
    "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/rows/test.rs";

/// Lowered arguments already contain values in requested key order.
#[test]
fn rows_succeeds() -> Result<(), OperatorFault> {
    let call = OperatorCall::Rows(literals(
        &["path", "resource"],
        &[&["a::Parse", "languages"], &["b::Lint", "linter"]],
    ));
    let mut work = test_worker::restore(&call, [], &[], Vec::new(), Off)?;
    let NodeTable::Materialized(table) = test_worker::execute(&mut work)? else {
        return Err(OperatorFault::NotRun);
    };
    let actual = table
        .rows_as_words()
        .iter()
        .map(|row| {
            row.iter()
                .map(|id| crate::test_streams::text(&mut work, *id))
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    crate::cases::check(
        ARCHIVED_ROWS,
        "each_table_is_a_row_of_the_texts_under_the_keys_in_order",
        &vec![
            vec![b"a::Parse".to_vec(), b"languages".to_vec()],
            vec![b"b::Lint".to_vec(), b"linter".to_vec()],
        ],
        &actual,
    );
    let empty_call = OperatorCall::Rows(literals(&["path"], &[]));
    let mut empty = test_worker::restore(&empty_call, [], &[], Vec::new(), Off)?;
    crate::cases::check(
        ARCHIVED_ROWS,
        "no_tables_are_no_rows",
        &Vec::<Vec<u64>>::new(),
        &crate::test_streams::output(&mut empty, 0)?,
    );
    Ok(())
}

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &crate::cases::operator_calls(),
        crate::cases::sample!(Rows, super::factory::new),
        crate::OperatorName::Rows,
        &[],
        crate::cases::projected(&[("name", ryo_table::CellKind::Symbol)]),
        crate::cases::Recipe::Rows,
    );
}
