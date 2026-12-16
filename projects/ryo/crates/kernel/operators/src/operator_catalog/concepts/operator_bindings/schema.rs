//! Resolve set operators against the supplied input schemas during binding.
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operator_catalog::concepts::paired_columns::schema::{DeclaredFieldIndex, StepShape};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::SetArguments;
use ryo_table::table::schema::{ColumnNumber, Shape};

/// Column order of a compatible right-hand input, indexed by the left schema.
#[derive(Debug)]
pub(crate) struct SetAlignment(Box<[ColumnNumber]>);
impl From<SetAlignment> for BoundOperation {
    fn from(SetAlignment(order): SetAlignment) -> Self {
        Self::Columns(order)
    }
}

/// Bind a one-to-one permutation of the right columns with matching names and kinds.
impl TryFrom<(&SetArguments, &[&Shape])> for SetAlignment {
    type Error = OperatorFault;
    fn try_from((arguments, inputs): (&SetArguments, &[&Shape])) -> Result<Self, Self::Error> {
        let shape = |step| {
            <&Shape>::try_from(StepShape {
                source: (&arguments.written_inputs, step),
                shapes: inputs,
            })
        };
        let left = shape(arguments.left)?;
        let right = shape(arguments.right)?;
        let left_fields = left.as_ref();
        let right_fields = right.as_ref();
        let order = left_fields
            .iter()
            .enumerate()
            .map(|(ordinal, field)| {
                // Name lookup returns the first declaration. A repeated name would
                // match the same right column twice and leave another unexamined.
                let first = ColumnNumber::from(DeclaredFieldIndex::try_from((left, &field.name))?);
                if usize::try_from(u32::from(first)) != Ok(ordinal) {
                    return Err(OperatorFault::ShapeMismatch);
                }
                DeclaredFieldIndex::try_from((right, &field.name)).map(ColumnNumber::from)
            })
            .collect::<Result<Vec<_>, _>>()?;
        if order.len() != right_fields.len()
            || left_fields.iter().zip(&order).any(|(field, &index)| {
                let Ok(offset) = usize::try_from(u32::from(index)) else {
                    return true;
                };
                right_fields
                    .get(offset)
                    .is_none_or(|right_field| right_field.kind != field.kind)
            })
        {
            return Err(OperatorFault::ShapeMismatch);
        }
        Ok(Self(order.into()))
    }
}
