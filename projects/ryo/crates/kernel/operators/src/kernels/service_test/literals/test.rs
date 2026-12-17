//! Literal IDs belong to the worker's current dictionary, even when the catalog selection is shared.
use crate::compare::concepts::binding_words::interface::BindingWordsServicePort;
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::concepts::recipe::interface::RecipeServicePort;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operands::types::ConstantRow;
use crate::operator_catalog::concepts::operator_bindings::types::SelectedRecipe;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorCall, OperatorName, RowsArguments, SharedRows};
use crate::run::service_test::Calls;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextLookup};

#[test]
fn literal_ids_follow_each_dictionary_through_both_binding_paths() {
    let events = Recorder::default();
    check(
        &crate::kernels::concepts::recipe_binding::service_test::worker(
            crate::kernel_fixture::symbols(events.clone()),
            Off,
        ),
    );
    // Two accepted rows of two cells each. Neither rejection may intern a cell.
    assert_eq!(events, Calls("symbols.intern", 4));
}

/// Retain row and column boundaries when reading an immutable recipe.
#[derive(Debug, PartialEq, Eq)]
struct LiteralIds(Vec<Vec<u32>>);

impl From<PreparedStep> for LiteralIds {
    fn from(step: PreparedStep) -> Self {
        assert_eq!(step.as_ref().name, OperatorName::Rows);
        let BoundOperation::Rows(rows) = step.0.data else {
            panic!("literal rows require a dictionary binding")
        };
        Self(
            rows.into_iter()
                .map(|row| row.into_iter().map(u32::from).collect())
                .collect(),
        )
    }
}

fn check(service: &(impl RecipeServicePort<OperatorCall> + BindingWordsServicePort)) {
    let fixture = crate::kernel_fixture::symbols(Off);
    let mut first = fixture.layer(&FrozenDictionary::default());
    let mut second = fixture.layer(&FrozenDictionary::default());
    let red = b"red".as_slice().into();
    let blue = b"blue".as_slice().into();
    let _first = fixture.intern(&mut first, red);
    let _second = fixture.intern(&mut second, blue);
    let rows: SharedRows = RowsArguments {
        columns: vec!["left".to_owned().into(), "right".to_owned().into()],
        rows: vec![ConstantRow {
            cells: vec!["red".to_owned().into(), "blue".to_owned().into()],
        }],
    }
    .into();
    let call = OperatorCall::Rows(rows.clone());
    let unexpected = crate::test_dispatch::numeric_shape(1);
    assert_eq!(
        service
            .bind_item(&call, &[&unexpected], &mut first)
            .map(LiteralIds::from),
        Err(OperatorFault::ShapeMismatch)
    );
    assert_eq!(
        service
            .bind_item(&call, &[], &mut first)
            .map(LiteralIds::from),
        Ok(LiteralIds(vec![vec![0, 1]]))
    );
    let invalid = SelectedRecipe::Rows(
        RowsArguments {
            columns: vec![],
            rows: vec![ConstantRow {
                cells: vec!["bad".to_owned().into()],
            }],
        }
        .into(),
    );
    assert_eq!(
        service
            .bind_selected(invalid, &mut second)
            .map(LiteralIds::from),
        Err(OperatorFault::LiteralRowWidth)
    );
    assert_eq!(
        service
            .bind_selected(SelectedRecipe::Rows(rows), &mut second)
            .map(LiteralIds::from),
        Ok(LiteralIds(vec![vec![1, 0]]))
    );
    assert_eq!(
        service.literals().find(&first, blue),
        TextLookup::Found(1.into())
    );
    assert_eq!(
        service.literals().find(&second, red),
        TextLookup::Found(1.into())
    );
}
