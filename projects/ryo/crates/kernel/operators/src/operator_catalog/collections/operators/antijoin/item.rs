//! Arguments of the antijoin operator.
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::prepare::concepts::steps::types::StepNumber;

/// `antijoin`: the rows of the left input whose key no row of the right input has.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AntijoinArguments {
    /// The rows kept.
    pub left: StepNumber,
    /// The rows that remove them.
    pub right: StepNumber,
    /// The left key's columns.
    pub left_on: Vec<ryo_table::ColumnName>,
    /// The right key's columns, in the same order.
    pub right_on: Vec<ryo_table::ColumnName>,
}

/// The input steps read by this call, in written order.
pub(crate) fn inputs(arguments: &AntijoinArguments) -> StepInputs {
    StepInputs(vec![arguments.left, arguments.right])
}

use crate::operator_catalog::concepts::columns::service::first;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::Shape;
/// Derive this operator’s output columns without reading any rows.
pub(crate) fn shape(_: &AntijoinArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(first(shapes)?.clone())
}

/// Exclude a left row when the right-hand store finds its complete key.
pub(crate) fn run(
    arguments: &AntijoinArguments,
    left: &impl ryo_table::TableColumns,
    right: &impl ryo_table::TableRead,
    left_shape: &Shape,
    right_shape: &Shape,
    writer: &mut impl ryo_table::TableWrite,
) -> Result<(), OperatorFault> {
    run_with_elision(
        arguments,
        left,
        right,
        left_shape,
        right_shape,
        crate::operator_catalog::concepts::arguments::types::FileDomain::General,
        writer,
    )
}

/// Exclude a left row when the right-hand store finds its complete key, ordering the primary
/// lookup column by selectivity and optionally eliding constant `CellKind::File` keys.
pub(crate) fn run_with_elision(
    arguments: &AntijoinArguments,
    left: &impl ryo_table::TableColumns,
    right: &impl ryo_table::TableRead,
    left_shape: &Shape,
    right_shape: &Shape,
    file_domain: crate::operator_catalog::concepts::arguments::types::FileDomain,
    writer: &mut impl ryo_table::TableWrite,
) -> Result<(), OperatorFault> {
    use crate::operator_catalog::concepts::columns::service::{
        all_columns, cursors, ordinals, row_numbers,
    };
    use crate::operator_catalog::concepts::select_execution::service::key_priority;
    use ryo_table::{CellKind, ColumnRead as _, RowHit, table::service::columns};
    if arguments.left_on.len() != arguments.right_on.len() {
        return Err(OperatorFault::ShapeMismatch);
    }
    let left_ords = ordinals(left_shape, &arguments.left_on)?;
    let right_ords = ordinals(right_shape, &arguments.right_on)?;
    let left_cols = columns(left_shape);
    let right_cols = columns(right_shape);
    let mut pairs: Vec<(ryo_table::ColumnNumber, ryo_table::ColumnNumber, CellKind)> = left_ords
        .into_iter()
        .zip(right_ords)
        .map(|(lo, ro)| {
            let lk = left_cols
                .get(usize::try_from(u32::from(lo)).unwrap_or(usize::MAX))
                .map_or(CellKind::File, |col| col.kind);
            let rk = right_cols
                .get(usize::try_from(u32::from(ro)).unwrap_or(usize::MAX))
                .map_or(CellKind::File, |col| col.kind);
            let kind = if lk == rk { lk } else { CellKind::File };
            (lo, ro, kind)
        })
        .collect();
    if file_domain
        == crate::operator_catalog::concepts::arguments::types::FileDomain::SingleFileClean
    {
        if pairs.len() >= 2 && pairs.iter().any(|(_, _, kind)| *kind != CellKind::File) {
            pairs.retain(|(_, _, kind)| *kind != CellKind::File);
        }
        if let Some((best_idx, _)) = pairs
            .iter()
            .enumerate()
            .max_by_key(|(_, (_, _, kind))| key_priority(*kind))
            && best_idx != 0
        {
            pairs.swap(0, best_idx);
        }
    } else if let Some((best_idx, _)) =
        pairs
            .iter()
            .enumerate()
            .max_by_key(|(_, (_, _, kind))| match kind {
                CellKind::Node => 5_u8,
                CellKind::File => 4_u8,
                CellKind::Span => 3_u8,
                CellKind::Symbol => 2_u8,
                CellKind::Number => 1_u8,
                CellKind::Flag => 0_u8,
            })
        && best_idx != 0
    {
        pairs.swap(0, best_idx);
    } else {
        // Cross-file primary key already prefers Node/File piece-pruning order.
    }
    let (ordered_left, ordered_right): (Vec<_>, Vec<_>) =
        pairs.into_iter().map(|(lo, ro, _)| (lo, ro)).unzip();
    let lhs = cursors(left, &ordered_left);
    let rhs = ordered_right;
    let right_tail = cursors(right, rhs.get(1..).unwrap_or_default());
    let output_columns = all_columns(left)?;
    for number in row_numbers(left.rows())? {
        let hit = match (lhs.split_first(), rhs.first()) {
            (Some((first, other)), Some(column)) => {
                right.find(*column, first.at(number), |at| {
                    if other
                        .iter()
                        .zip(&right_tail)
                        .all(|(left_column, right_column)| {
                            left_column.at(number) == right_column.at(at)
                        })
                    {
                        RowHit::Hit
                    } else {
                        RowHit::Miss
                    }
                }) == RowHit::Hit
            }
            _ => usize::from(right.rows()) != 0,
        };
        if !hit {
            crate::operator_catalog::concepts::columns::service::selected(
                writer,
                left,
                &output_columns,
                number,
            );
        }
    }
    Ok(())
}

item!(Antijoin, AntijoinArguments);
