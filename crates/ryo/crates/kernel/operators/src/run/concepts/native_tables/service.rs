//! Read a projected relation directly from the current file's native syntax data.
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::TreeForm;
use crate::run::concepts::resources::interface::Resources;
use crate::run::interface::PlanInputs;
use crate::run::types::{FieldWords, FileBuffers, NativeExtent, TextCarriage};

use ryo_symbols::Intern as _;
use ryo_table::{CellWord, ColumnNumber, Count, Offset, Position, Shape, TableWrite as _, Tables};
use ryo_tree::{TokenText, TreeRead as _, TreeText as _};

/// A place in the original input, measured in physical lines and bytes.
struct SourcePlace {
    /// Line number beginning at one.
    line: Count,
    /// Byte displacement from the line's start, beginning at zero.
    column: Count,
}

/// CR, LF and CRLF each introduce one physical line.
fn location(
    starts: &mut Vec<Count>,
    source: crate::run::concepts::resources::types::OpenFileBytes<'_>,
    offset: Offset,
) -> Result<SourcePlace, OperatorFault> {
    let bytes = <&[u8]>::from(source);
    let offset =
        usize::try_from(u32::from(offset)).map_err(|_overflow| OperatorFault::InvalidSpan)?;
    if offset > bytes.len() {
        return Err(OperatorFault::InvalidSpan);
    }
    if starts.is_empty() {
        starts.push(0.into());
        for (index, byte) in bytes.iter().enumerate() {
            if *byte == b'\n' || *byte == b'\r' && bytes.get(index + 1) != Some(&b'\n') {
                starts.push((index + 1).into());
            }
        }
    }
    let line = starts.partition_point(|start| usize::from(*start) <= offset);
    let start = starts
        .get(line.checked_sub(1).ok_or(OperatorFault::InvalidSpan)?)
        .ok_or(OperatorFault::InvalidSpan)?;
    Ok(SourcePlace {
        line: line.into(),
        column: (offset - usize::from(*start)).into(),
    })
}

/// Intern one source spelling and return its table word.
fn symbol(resources: &mut impl Resources, bytes: ryo_symbols::TextBytes<'_>) -> CellWord {
    u64::from(u32::from(resources.symbols().intern(bytes))).into()
}

/// The prepared physical columns of one native relation.
#[derive(Clone, Copy)]
pub(crate) struct Projection<'a> {
    /// Stable place of the projection in the prepared plan.
    pub writer: crate::run::types::WriterSlot,
    /// Declared output names, kinds, and their order.
    pub shape: &'a Shape,
    /// Native relation providing the values.
    pub form: TreeForm,
    /// Explicit source ordinals, or implicit leading columns when empty.
    pub columns: &'a [ColumnNumber],
}

/// Project only the requested physical columns. Text interning can borrow a decoded spelling from
/// the tree. A source spelling crosses the two different borrows of Resources in reusable scratch.
pub(crate) fn materialize<S>(
    buffers: &mut FileBuffers<S>,
    inputs: &impl PlanInputs<S>,
    resources: &mut impl Resources,
    projection: Projection<'_>,
    extent: NativeExtent,
    file: CellWord,
) -> Result<S::Table, OperatorFault>
where
    S: Tables,
{
    let tree = inputs.tree();
    let limit = match extent {
        NativeExtent::Own => usize::try_from(u32::from(tree.own_end()))
            .map_err(|_cause| OperatorFault::ShapeMismatch)?,
        NativeExtent::Whole => usize::from(tree.element_count()),
        NativeExtent::Filled => return Err(OperatorFault::WrongOperation),
    };
    project(
        buffers,
        inputs,
        resources,
        projection,
        file,
        (0..limit).map(|id| {
            u32::try_from(id)
                .map(Position::from)
                .map_err(|_overflow| OperatorFault::ShapeMismatch)
        }),
    )
}

/// Write projected rows in the position order selected by the full reader or by an index.
pub(crate) fn project<S>(
    buffers: &mut FileBuffers<S>,
    inputs: &impl PlanInputs<S>,
    resources: &mut impl Resources,
    projection: Projection<'_>,
    file: CellWord,
    positions: impl ExactSizeIterator<Item = Result<Position, OperatorFault>>,
) -> Result<S::Table, OperatorFault>
where
    S: Tables,
{
    let Projection {
        writer,
        shape,
        form,
        columns,
    } = projection;
    let width = ryo_table::table::service::columns(shape).len();
    let physical_width = match form {
        TreeForm::Elements | TreeForm::Edges => 5_u32,
        TreeForm::Places => 9_u32,
        TreeForm::TokenLinks => return Err(OperatorFault::WrongOperation),
    };
    let valid = if columns.is_empty() {
        u32::try_from(width).is_ok_and(|requested| requested <= physical_width)
    } else {
        columns.len() == width
            && columns
                .iter()
                .all(|ordinal| u32::from(*ordinal) < physical_width)
    };
    if !valid {
        return Err(OperatorFault::ShapeMismatch);
    }
    let tree = inputs.tree();
    let mut out = crate::run::concepts::writers::service::temporary_writer(
        buffers,
        writer,
        shape,
        positions.len().into(),
    )?;
    let mut fields = std::iter::repeat_with(|| ryo_table::TableFill::take(&mut out))
        .take(width)
        .collect::<Vec<_>>();
    let written = positions.into_iter().try_for_each(|number| {
        let at = number?;
        if form == TreeForm::Edges && (u32::from(at) == 0 || tree.parent_of(at) == at) {
            return Ok(());
        }
        if fields.is_empty() {
            out.row(&[]);
        }
        for (ordinal, field) in fields.iter_mut().enumerate() {
            let physical = match columns.get(ordinal) {
                Some(column) => *column,
                None => u32::try_from(ordinal)
                    .map_err(|_overflow| OperatorFault::ShapeMismatch)?
                    .into(),
            };
            let word = native_word(buffers, inputs, resources, form, at, physical, file)?;
            field.push(word);
        }
        Ok(())
    });
    for mut field in fields {
        if written.is_err() {
            field.clear();
        }
        ryo_table::TableFill::column(&mut out, field);
    }
    let table = out.finish();
    if let Err(fault) = written {
        buffers.as_mut().store.release(table);
        return Err(fault);
    }
    buffers.as_mut().temporaries.push(table.clone());
    Ok(table)
}

/// Decode one requested physical column at a validated tree position. Reading token text can intern
/// a spelling, so callers retain the original position and requested-column order.
fn native_word<S>(
    buffers: &mut FileBuffers<S>,
    inputs: &impl PlanInputs<S>,
    resources: &mut impl Resources,
    form: TreeForm,
    at: Position,
    physical: ColumnNumber,
    file: CellWord,
) -> Result<CellWord, OperatorFault>
where
    S: Tables,
{
    let tree = inputs.tree();
    let span = || tree.span_of(at);
    let physical = u32::from(physical);
    Ok(match (form, physical) {
        (TreeForm::Elements | TreeForm::Places, 0) | (TreeForm::Edges, 1) => {
            u64::from(u32::from(at)).into()
        }
        (TreeForm::Elements, 1) => *inputs
            .kind_words()
            .get(usize::from(u16::from(tree.kind_of(at))))
            .ok_or(OperatorFault::Unbound)?,
        (TreeForm::Elements, 2) => {
            let kind = usize::from(u16::from(tree.kind_of(at)));
            if inputs.text_kinds().get(kind) == Some(&TextCarriage::Carries) {
                match tree.decoded_of(at) {
                    TokenText::Decoded(text) => {
                        symbol(resources, <&str>::from(text).as_bytes().into())
                    }
                    TokenText::AsWritten => {
                        let range = span();
                        let bytes = <&[u8]>::from(resources.source())
                            .get(
                                usize::try_from(u32::from(range.start))
                                    .map_err(|_overflow| OperatorFault::InvalidSpan)?
                                    ..usize::try_from(u32::from(range.end))
                                        .map_err(|_overflow| OperatorFault::InvalidSpan)?,
                            )
                            .ok_or(OperatorFault::InvalidSpan)?;
                        buffers.as_mut().spelling.0.clear();
                        buffers.as_mut().spelling.0.extend_from_slice(bytes);
                        symbol(resources, buffers.as_ref().spelling.0.as_slice().into())
                    }
                }
            } else {
                symbol(resources, [].as_slice().into())
            }
        }
        (TreeForm::Elements, 3) | (TreeForm::Edges, 4) | (TreeForm::Places, 1) => file,
        (TreeForm::Elements, 4) | (TreeForm::Places, 2) => {
            let range = span();
            ((u64::from(u32::from(range.start)) << u32::BITS) | u64::from(u32::from(range.end)))
                .into()
        }
        (TreeForm::Edges, 0) => u64::from(u32::from(tree.parent_of(at))).into(),
        (TreeForm::Edges, 2) => u64::from(u32::from(tree.ordinal_of(at))).into(),
        (TreeForm::Edges, 3) => {
            let fields = match inputs.field_words() {
                FieldWords::Fixed(words) | FieldWords::File(words) => words,
            };
            fields
                .get(usize::from(u16::from(tree.field_of(at))))
                .copied()
                .unwrap_or_else(|| symbol(resources, [].as_slice().into()))
        }
        (TreeForm::Places, 3 | 4 | 7 | 8) => {
            let range = span();
            let offset = if matches!(physical, 3 | 7) {
                range.start
            } else {
                range.end
            };
            let place = location(&mut buffers.as_mut().lines, resources.source(), offset)?;
            u64::try_from(usize::from(if physical < 7 {
                place.line
            } else {
                place.column
            }))
            .map_err(|_cause| OperatorFault::InvalidSpan)?
            .into()
        }
        (TreeForm::Places, 5 | 6) => {
            let range = span();
            u64::from(u32::from(if physical == 5 {
                range.start
            } else {
                range.end
            }))
            .into()
        }
        _ => return Err(OperatorFault::ShapeMismatch),
    })
}
