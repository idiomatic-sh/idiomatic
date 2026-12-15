//! Resolve the authored source order and derive the checked alignment of both input schemas.
use super::service::ordinal;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operands::types::StepInputs;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::SetArguments;
use crate::steps::types::{SourceOrdinal, StepNumber};
use ryo_table::table::schema::Shape;

/// Step identity in the context of one operator's authored sequence.
pub(crate) struct WrittenStep {
    /// Position selected by the first occurrence in the authored inputs.
    pub(crate) ordinal: SourceOrdinal,
}

impl TryFrom<(&StepInputs, StepNumber)> for WrittenStep {
    type Error = OperatorFault;
    fn try_from((inputs, step): (&StepInputs, StepNumber)) -> Result<Self, Self::Error> {
        inputs
            .0
            .iter()
            .position(|input| *input == step)
            .map(|ordinal| Self {
                ordinal: ordinal.into(),
            })
            .ok_or(OperatorFault::MissingInput)
    }
}

/// Schemas supplied in the written order, resolved by step identity.
pub(crate) struct StepShape<'s, 'a> {
    /// Source to resolve.
    pub(crate) source: (&'s StepInputs, StepNumber),
    /// Input declarations in exactly the same positions as the authored steps.
    pub(crate) shapes: &'s [&'a Shape],
}
impl<'a> TryFrom<StepShape<'_, 'a>> for &'a Shape {
    type Error = OperatorFault;
    fn try_from(input: StepShape<'_, 'a>) -> Result<Self, Self::Error> {
        let position = WrittenStep::try_from(input.source)?.ordinal;
        input
            .shapes
            .get(usize::from(position))
            .copied()
            .ok_or(OperatorFault::MissingInput)
    }
}

/// Column order of a compatible right-hand input, indexed by the left schema.
#[derive(Debug)]
pub(crate) struct SetAlignment(Box<[ryo_table::table::schema::ColumnNumber]>);
impl From<SetAlignment> for BoundOperation {
    fn from(SetAlignment(order): SetAlignment) -> Self {
        Self::Columns(order)
    }
}

/// Resolve the first matching column for each left-hand field and verify both widths and kinds.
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
            .map(|field| ordinal(right, &field.name))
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
