//! Resolve the authored source order and derive the checked alignment of both input schemas.
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operands::types::{OutputColumn, Side, StepInputs};

use crate::operator_catalog::errors::{NoColumnNamedFault, OperatorFault};
use crate::operator_catalog::types::SetArguments;
use crate::steps::types::{SourceOrdinal, StepNumber};
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellWord, ColumnName, NameText, RowCount, RowNumber, ShapeColumn};
use std::iter::Take;
use std::ops::RangeInclusive;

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
pub(crate) struct SetAlignment(Box<[ColumnNumber]>);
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
            .map(|field| DeclaredFieldIndex::try_from((right, &field.name)).map(ColumnNumber::from))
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

/// Input declarations in encounter order when the operation uses the primary source.
pub(crate) struct InputShapes<'s, 'a>(pub &'s [&'a Shape]);

impl<'a> TryFrom<InputShapes<'_, 'a>> for &'a Shape {
    type Error = OperatorFault;
    fn try_from(InputShapes(inputs): InputShapes<'_, 'a>) -> Result<Self, Self::Error> {
        inputs.first().copied().ok_or(OperatorFault::MissingInput)
    }
}

/// The left and right schemas paired with each requested output's source side.
pub(crate) struct SidedOutput<'a> {
    /// Exactly two source declarations in encounter order.
    pub inputs: &'a [&'a Shape],
    /// Output names and the columns providing their kinds.
    pub output: &'a [OutputColumn],
}

/// Ordered fields with each kind resolved against the requested side.
pub(crate) struct OutputShape(Shape);

impl From<OutputShape> for Shape {
    fn from(OutputShape(shape): OutputShape) -> Self {
        shape
    }
}

impl TryFrom<SidedOutput<'_>> for OutputShape {
    type Error = OperatorFault;
    fn try_from(SidedOutput { inputs, output }: SidedOutput<'_>) -> Result<Self, Self::Error> {
        let [left, right] = inputs else {
            return Err(OperatorFault::MissingInput);
        };
        output
            .iter()
            .map(|item| {
                let shape = match item.side {
                    Side::Left => left,
                    Side::Right => right,
                };
                Ok(ShapeColumn {
                    name: item.name.clone(),
                    kind: <&ShapeColumn>::try_from(NamedField(shape, &item.column))?.kind,
                })
            })
            .collect::<Result<Vec<_>, _>>()
            .map(|fields| Self(Shape::from(fields)))
    }
}

/// Symbol or node address stored in the low half of a table word.
pub(crate) struct LowOrdinal(pub u32);
impl From<CellWord> for LowOrdinal {
    fn from(cell: CellWord) -> Self {
        let [least, second, third, fourth, ..] = u64::from(cell).to_le_bytes();
        Self(u32::from_le_bytes([least, second, third, fourth]))
    }
}

/// Checked positions in a table, including the maximum 32-bit row number.
#[derive(Debug)]
pub(crate) struct RowNumbers(Take<RangeInclusive<u32>>);
impl TryFrom<RowCount> for RowNumbers {
    type Error = OperatorFault;
    fn try_from(count: RowCount) -> Result<Self, Self::Error> {
        let length = usize::from(count);
        if length > 0 && u32::try_from(length - 1).is_err() {
            return Err(OperatorFault::ShapeMismatch);
        }
        Ok(Self((0..=u32::MAX).take(length)))
    }
}
// The checked take length always fits in usize and never exceeds the inclusive range.
impl ExactSizeIterator for RowNumbers {}
impl Iterator for RowNumbers {
    type Item = RowNumber;
    fn next(&mut self) -> Option<Self::Item> {
        self.0.next().map(RowNumber::from)
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
    fn nth(&mut self, n: usize) -> Option<Self::Item> {
        self.0.nth(n).map(RowNumber::from)
    }
}

/// A field requested by its declared name, borrowing the original declaration.
pub(crate) struct NamedField<'a, 'n>(pub &'a Shape, pub &'n ColumnName);
impl<'a> TryFrom<NamedField<'a, '_>> for &'a ShapeColumn {
    type Error = OperatorFault;
    fn try_from(NamedField(shape, name): NamedField<'a, '_>) -> Result<Self, Self::Error> {
        shape
            .as_ref()
            .iter()
            .find(|column| &column.name == name)
            .ok_or_else(|| {
                OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
                    name: name.clone(),
                    shape: shape.clone(),
                }))
            })
    }
}

/// A field position requested by a borrowed spelling.
pub(crate) struct BorrowedIndex<'a>(pub &'a Shape, pub NameText<'a>);

/// Ordinal of the first matching field in a supplied schema.
pub(crate) struct DeclaredFieldIndex(ColumnNumber);

impl From<DeclaredFieldIndex> for ColumnNumber {
    fn from(DeclaredFieldIndex(index): DeclaredFieldIndex) -> Self {
        index
    }
}

impl TryFrom<BorrowedIndex<'_>> for DeclaredFieldIndex {
    type Error = OperatorFault;
    fn try_from(BorrowedIndex(shape, name): BorrowedIndex<'_>) -> Result<Self, Self::Error> {
        ColumnNumber::try_from((shape, name))
            .map(Self)
            .map_err(|_cause| {
                OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
                    name: <&str>::from(name).to_owned().into(),
                    shape: shape.clone(),
                }))
            })
    }
}

impl TryFrom<(&Shape, &ColumnName)> for DeclaredFieldIndex {
    type Error = OperatorFault;
    fn try_from((shape, name): (&Shape, &ColumnName)) -> Result<Self, Self::Error> {
        Self::try_from(BorrowedIndex(shape, name.as_ref().into()))
    }
}

/// Input ordinals in the authored order, including repeated requests.
pub(crate) struct DeclaredFieldIndices(Vec<ColumnNumber>);

impl From<DeclaredFieldIndices> for Vec<ColumnNumber> {
    fn from(DeclaredFieldIndices(indices): DeclaredFieldIndices) -> Self {
        indices
    }
}

impl TryFrom<(&Shape, &[ColumnName])> for DeclaredFieldIndices {
    type Error = OperatorFault;
    fn try_from((shape, names): (&Shape, &[ColumnName])) -> Result<Self, Self::Error> {
        names
            .iter()
            .map(|name| DeclaredFieldIndex::try_from((shape, name)).map(ColumnNumber::from))
            .collect::<Result<_, _>>()
            .map(Self)
    }
}

/// Projection preserving duplicate fields.
pub(crate) struct SelectedFields(Vec<ShapeColumn>);

impl From<SelectedFields> for Vec<ShapeColumn> {
    fn from(SelectedFields(fields): SelectedFields) -> Self {
        fields
    }
}

impl TryFrom<(&Shape, &[ColumnName])> for SelectedFields {
    type Error = OperatorFault;
    fn try_from((shape, names): (&Shape, &[ColumnName])) -> Result<Self, Self::Error> {
        names
            .iter()
            .map(|name| <&ShapeColumn>::try_from(NamedField(shape, name)).cloned())
            .collect::<Result<_, _>>()
            .map(Self)
    }
}

/// Existing fields followed by computed fields.
pub(crate) struct ExtendedFields<'a, T>(pub &'a Shape, pub T);
impl<T: IntoIterator<Item = ShapeColumn>> From<ExtendedFields<'_, T>> for Shape {
    fn from(ExtendedFields(shape, extra): ExtendedFields<'_, T>) -> Self {
        shape
            .as_ref()
            .iter()
            .cloned()
            .chain(extra)
            .collect::<Vec<_>>()
            .into()
    }
}
