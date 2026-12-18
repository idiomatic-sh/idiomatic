//! Literal rows retain dictionary identity, declared column order and zero-width multiplicity.
use super::super::interface::OperatorsItem;
use crate::cases::Recipe;
use crate::file_resources::interface::FileResourcesServicePort as _;
use crate::kernels::concepts::recipe::interface::RecipeServicePort;
use crate::operands::types::ConstantRow;
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::operator_bindings::types::SelectedRecipe;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::operator_catalog::types::OperatorName;
use crate::operator_catalog::types::{RowsArguments, SharedRows};
use crate::run::types::NodeTable;
use crate::test_worker;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextLookup};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;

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
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let arguments = literals(&["one", "two"], &[&["old", "again"], &["wrong"]]);
    let mut symbols = fixture_words.layer(&FrozenDictionary::default());
    let result = RecipeServicePort::bind_item(
        &crate::kernels::concepts::recipe_binding::service_test::worker(fixture_words.clone(), Off),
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
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let arguments = literals(
        &["path", "resource"],
        &[
            &["a::Parse", "languages"],
            &["b::Lint", "linter"],
            &["a::Parse", "languages"],
        ],
    );
    let call = OperatorCall::Rows(arguments);
    let recorder = Recorder::default();
    let mut work = test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &call,
        [],
        &[],
        Vec::new(),
        recorder.clone(),
    )?;
    let NodeTable::Materialized(table) = test_worker::execute(&mut work)? else {
        return Err(OperatorFault::NotRun);
    };
    let snapshot = recorder.snapshot().expect("worker measurements");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(
        points["ryo_operators::operator_catalog::collections::operators::rows::item::run"].calls,
        1
    );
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
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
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
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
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
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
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
        operator_sample!(Rows, super::factory::new),
        OperatorName::Rows,
        &[],
        crate::cases::projected(&[("name", CellKind::Symbol)]),
        Recipe::Rows,
    );
}

/// Preserve the identity and schema while supplying a different prepared spelling.
struct ChangedSpelling<'a>(&'a SharedRows);

impl OperatorsItem for ChangedSpelling<'_> {
    const NAME: OperatorName = OperatorName::Rows;
    fn name(&self) -> OperatorName {
        Self::NAME
    }
    fn inputs(&self) -> StepInputs {
        super::factory::new(self.0).inputs()
    }
    fn shape(&self, inputs: &[&Shape]) -> Result<Shape, OperatorFault> {
        super::factory::new(self.0).shape(inputs)
    }
    fn prepare(&self, inputs: &[&Shape]) -> Result<SelectedRecipe, OperatorFault> {
        let changed = literals(&["name"], &[&["substituted"]]);
        super::factory::new(&changed).prepare(inputs)
    }
}

#[test]
fn item_contract_rejects_an_altered_selected_spelling() {
    let failure = std::panic::catch_unwind(|| {
        crate::cases::check_operator(
            &crate::cases::operator_calls(),
            operator_sample!(Rows, ChangedSpelling),
            OperatorName::Rows,
            &[],
            crate::cases::projected(&[("name", CellKind::Symbol)]),
            Recipe::Rows,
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

#[test]
fn literal_tables_reject_upstream_schemas() {
    let rows = literals(&["name"], &[&["value"]]);
    let item = super::factory::new(&rows);
    let upstream = crate::test_operations::schema();
    assert_eq!(item.shape(&[&upstream]), Err(OperatorFault::ShapeMismatch));
    assert_eq!(
        item.prepare(&[&upstream]).unwrap_err(),
        OperatorFault::ShapeMismatch
    );
}
