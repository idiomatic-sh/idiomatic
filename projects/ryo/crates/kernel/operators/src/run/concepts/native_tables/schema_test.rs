//! Check implicit and explicit physical ordinals before reading any tree element.
use super::schema::{NativeProjection, NativeWidth};
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::TreeForm;
use crate::run::types::ColumnMask;
use crate::run::types::WriterSlot;
use crate::test_dispatch;

#[test]
fn native_width_checks_columns_even_for_an_empty_scan() {
    let shape = test_dispatch::numeric_shape(2);
    let mut projection = NativeProjection {
        writer: WriterSlot::Source,
        shape: &shape,
        form: TreeForm::Elements,
        columns: &[],
        used_columns: ColumnMask::ALL,
    };
    assert_eq!(NativeWidth::try_from(projection), Ok(NativeWidth(2)));
    let short = [0.into()];
    projection.columns = &short;
    assert_eq!(
        NativeWidth::try_from(projection),
        Err(OperatorFault::ShapeMismatch)
    );
    let last_place = [8.into(), 1.into()];
    projection.columns = &last_place;
    assert_eq!(
        NativeWidth::try_from(projection),
        Err(OperatorFault::ShapeMismatch)
    );
    projection.form = TreeForm::Places;
    assert_eq!(NativeWidth::try_from(projection), Ok(NativeWidth(2)));
    projection.form = TreeForm::TokenLinks;
    assert_eq!(
        NativeWidth::try_from(projection),
        Err(OperatorFault::WrongOperation)
    );
}
