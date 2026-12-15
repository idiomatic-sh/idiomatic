//! Literal rows retain dictionary identity, declared column order and zero-width multiplicity.
use crate::operator_catalog::types::{RowsArguments, SharedRows};
use crate::test_worker;
use crate::{ConstantRow, NodeTable, OperatorCall, OperatorFault, Resources as _};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::TextLookup;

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
    let fixture_words = ryo_symbols::factory::new(Off);
    let arguments = literals(&["one", "two"], &[&["old", "again"], &["wrong"]]);
    let mut symbols = fixture_words.layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
    let result =
        crate::operator_catalog::collections::operators::interface::OperatorRecipeServicePort::bind_item(
            &test_worker::kernels(fixture_words.clone(), Off),
            &OperatorCall::Rows(arguments),
            &[],
            &mut symbols,
        );
    assert!(matches!(result, Err(OperatorFault::LiteralRowWidth)));
    assert_eq!(
        OperatorFault::LiteralRowWidth.to_string(),
        "literal row width"
    );
    assert!(matches!(
        fixture_words.find(&symbols, b"old".as_slice().into()),
        TextLookup::Found(_)
    ));
    assert!(matches!(
        fixture_words.find(&symbols, b"again".as_slice().into()),
        TextLookup::Found(_)
    ));
    assert_eq!(
        fixture_words.find(&symbols, b"wrong".as_slice().into()),
        TextLookup::Missing
    );
}

#[test]
fn literal_rows_lend_ordered_symbol_identities_to_the_store() -> Result<(), OperatorFault> {
    let fixture_words = ryo_symbols::factory::new(Off);
    let arguments = literals(
        &["path", "resource"],
        &[
            &["a::Parse", "languages"],
            &["b::Lint", "linter"],
            &["a::Parse", "languages"],
        ],
    );
    let call = OperatorCall::Rows(arguments);
    let mut work = test_worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &call,
        [],
        &[],
        Vec::new(),
        Off,
    )?;
    let NodeTable::Materialized(table) = test_worker::execute(&mut work)? else {
        return Err(OperatorFault::NotRun);
    };
    assert!(table.names().eq(["path", "resource"]));
    let symbols = work.context.symbols();
    let id = |word: &[u8]| match fixture_words.find(&*symbols, word.into()) {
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
    let mut work = test_worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &call,
        [],
        &[],
        Vec::new(),
        Off,
    )?;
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
    let mut work = test_worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &call,
        [],
        &[],
        Vec::new(),
        Off,
    )?;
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
    let mut empty = test_worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &empty_call,
        [],
        &[],
        Vec::new(),
        Off,
    )?;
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
        crate::cases::projected(&[("name", ryo_table::table::types::CellKind::Symbol)]),
        crate::cases::Recipe::Rows,
    );
}

/// Preserve the identity and schema while supplying a different prepared spelling.
struct ChangedSpelling<'a>(&'a SharedRows);

impl super::super::interface::OperatorsItem for ChangedSpelling<'_> {
    const NAME: crate::OperatorName = crate::OperatorName::Rows;
    fn name(&self) -> crate::OperatorName {
        Self::NAME
    }
    fn inputs(&self) -> crate::StepInputs {
        super::factory::new(self.0).inputs()
    }
    fn shape(
        &self,
        inputs: &[&ryo_table::table::schema::Shape],
    ) -> Result<ryo_table::table::schema::Shape, OperatorFault> {
        super::factory::new(self.0).shape(inputs)
    }
    fn prepare(
        &self,
        inputs: &[&ryo_table::table::schema::Shape],
    ) -> Result<crate::operator_catalog::types::SelectedRecipe, OperatorFault> {
        let changed = literals(&["name"], &[&["substituted"]]);
        super::factory::new(&changed).prepare(inputs)
    }
}

#[test]
fn item_contract_rejects_an_altered_selected_spelling() {
    let failure = std::panic::catch_unwind(|| {
        crate::cases::check_operator(
            &crate::cases::operator_calls(),
            crate::cases::sample!(Rows, ChangedSpelling),
            crate::OperatorName::Rows,
            &[],
            crate::cases::projected(&[("name", ryo_table::table::types::CellKind::Symbol)]),
            crate::cases::Recipe::Rows,
        );
    })
    .expect_err("checking a fresh catalog would conceal the wrong spelling");
    assert!(
        failure
            .downcast_ref::<String>()
            .expect("spelling mismatch")
            .contains("selected row spelling")
    );
}
