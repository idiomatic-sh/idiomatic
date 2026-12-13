//! Arguments of the order operator.
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::arguments::types::{
    OrderComparison, OrderKind, SortDirection,
};
use crate::operator_catalog::concepts::column_field::interface::ColumnField as _;
use crate::operator_catalog::concepts::input_shapes::interface::InputShapes as _;
use crate::operator_catalog::concepts::read_columns::interface::ReadColumns as _;
use crate::operator_catalog::concepts::row_numbers::interface::RowNumbers as _;
use crate::operator_catalog::concepts::shape_columns::interface::ShapeColumns as _;
use crate::prepare::concepts::steps::types::StepNumber;
use crate::run::concepts::resources::interface::Resources;
use crate::run::concepts::resources::service as groups;

/// Partitioning, comparison order and the output ordinal columns.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OrderArguments {
    /// Input step furnishing the source rows.
    pub from: StepNumber,
    /// Columns identifying each partition, in written order.
    pub keys: Vec<ryo_table::ColumnName>,
    /// Comparison keys in decreasing priority.
    pub by: Vec<OrderComparison>,
    /// Name of the output position column.
    pub position: ryo_table::ColumnName,
    /// Name of the output rank column.
    pub rank: ryo_table::ColumnName,
    /// Name of the output distance between successive ranks.
    pub step: ryo_table::ColumnName,
}

/// The input steps read by this call, in written order.
fn inputs(arguments: &OrderArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{CellKind, Shape};
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &OrderArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(shapes.primary()?.append_fields([
        arguments.rank.field(CellKind::Number),
        arguments.step.field(CellKind::Number),
    ]))
}

use super::types::{Key, SortBytes, SortText};
use crate::compare::collections::functions::natural_lt::item::order;
use crate::compare::types::ScalarText;
use std::cmp::Ordering;

/// Compare the same character and decimal runs as a bound natural comparison.
fn natural_cmp(left: &SortText, right: &SortText) -> Ordering {
    order(ScalarText(&left.0), ScalarText(&right.0))
}

/// Compare operands prepared for the same order column.
fn compare(left: &Key, right: &Key) -> Ordering {
    match (left, right) {
        (Key::Null, Key::Null) => Ordering::Equal,
        (Key::Null, _) => Ordering::Less,
        (_, Key::Null) => Ordering::Greater,
        (Key::Number(first), Key::Number(second)) => first.cmp(second),
        (Key::Text(first), Key::Text(second)) => first.cmp(second),
        (Key::Natural(first), Key::Natural(second)) => natural_cmp(first, second),
        (
            Key::Folded {
                lower: first,
                original: original_first,
            },
            Key::Folded {
                lower: second,
                original: original_second,
            },
        ) => {
            let result = natural_cmp(first, second);
            if result == Ordering::Equal && first == second {
                natural_cmp(original_first, original_second)
            } else {
                result
            }
        }
        // Each pair belongs to one order column, so different present modes never meet.
        (Key::Number(_) | Key::Text(_) | Key::Natural(_) | Key::Folded { .. }, _) => {
            Ordering::Equal
        }
    }
}

/// Resolve a non-identical word with the formatting rules of its declared sort mode.
fn prepared(
    resources: &mut impl Resources,
    kind: CellKind,
    how: OrderKind,
    word: ryo_table::CellWord,
) -> Key {
    use ryo_symbols::Lookup as _;
    let number = u64::from(word);
    if number == u64::MAX {
        return Key::Null;
    }
    if how == OrderKind::Number {
        return Key::Number(number.cast_signed().into());
    }
    let bytes = match kind {
        CellKind::Symbol => {
            let [first, second, third, fourth, ..] = number.to_le_bytes();
            let id = u32::from_le_bytes([first, second, third, fourth]);
            <&[u8]>::from(resources.symbols().text(id.into())).to_vec()
        }
        CellKind::File => <&[u8]>::from(resources.path(word)).to_vec(),
        CellKind::Number => number.cast_signed().to_string().into_bytes(),
        CellKind::Node | CellKind::Flag | CellKind::Span => number.to_string().into_bytes(),
    };
    match how {
        OrderKind::Text => Key::Text(SortBytes(bytes.into())),
        OrderKind::Natural | OrderKind::NaturalFolded => {
            let original = SortText(String::from_utf8_lossy(&bytes).into());
            if how == OrderKind::NaturalFolded {
                Key::Folded {
                    lower: SortText(original.0.to_lowercase().into()),
                    original,
                }
            } else {
                Key::Natural(original)
            }
        }
        OrderKind::Number => Key::Number(number.cast_signed().into()),
    }
}

/// Rank and change from the previous physical position within the same partition.
struct Ranking {
    /// Zero-based sort rank.
    rank: std::cell::Cell<ryo_table::CellWord>,
    /// Less, equal or greater encoded as 0, 1 or 2 respectively.
    step: std::cell::Cell<ryo_table::CellWord>,
}

/// Sort one row using the comparison cache and write ordinal values back to original input order.
#[derive(Clone, Copy)]
struct Entry<'a> {
    /// Actual row in the borrowed table.
    row: ryo_table::RowNumber,
    /// One lazily resolved operand per comparison column.
    cached: &'a [std::cell::OnceCell<Key>],
    /// Destination slots borrowed from the output ranks array.
    ranking: &'a Ranking,
}

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::super::interface::OrderKernel for Owner
{
    type Arguments = OrderArguments;
    /// Compute per-partition rank and change in positional order, then emit rows in source order.
    fn order(
        &self,
        arguments: &OrderArguments,
        input: &impl ryo_table::TableColumns,
        shape: &Shape,
        resources: &mut impl Resources,
        writer: &mut impl ryo_table::TableWrite,
    ) -> Result<(), OperatorFault> {
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                use crate::run::concepts::row_groups::schema::Groups;
                use ryo_table::ColumnRead as _;
                let keys = input.cursors(&shape.ordinals(&arguments.keys)?);
                let position = input.column(shape.ordinal(&arguments.position)?);
                let mut comparisons = Vec::with_capacity(arguments.by.len());
                for comparison in &arguments.by {
                    let id = shape.ordinal(&comparison.column)?;
                    comparisons.push((
                        input.column(id),
                        input.kind(id),
                        comparison.kind,
                        comparison.direction,
                    ));
                }
                let length = usize::from(input.rows());
                let cache_size = length
                    .checked_mul(comparisons.len())
                    .ok_or(OperatorFault::ShapeMismatch)?;
                let cached_keys = std::iter::repeat_with(std::cell::OnceCell::new)
                    .take(cache_size)
                    .collect::<Vec<_>>();
                let mut caches = cached_keys.chunks(comparisons.len().max(1));
                let rankings = std::iter::repeat_with(|| Ranking {
                    rank: std::cell::Cell::new(0_u64.into()),
                    step: std::cell::Cell::new(2_u64.into()),
                })
                .take(length)
                .collect::<Vec<_>>();
                let mut partitions = Groups::<Vec<Entry<'_>>>::default();
                for (row, ranking) in input.rows().row_numbers()?.zip(&rankings) {
                    let ordinal = groups::position(&mut partitions, &keys, row);
                    groups::data(&mut partitions, ordinal)?.push(Entry {
                        row,
                        ranking,
                        cached: caches.next().unwrap_or_default(),
                    });
                }
                let mut compare_rows = |left: &Entry<'_>, right: &Entry<'_>| {
                    for ((column, kind, mode, direction), (left_cache, right_cache)) in
                        comparisons.iter().zip(left.cached.iter().zip(right.cached))
                    {
                        let first = column.at(left.row);
                        let second = column.at(right.row);
                        if first == second {
                            continue;
                        }
                        let left_key =
                            left_cache.get_or_init(|| prepared(resources, *kind, *mode, first));
                        let right_key =
                            right_cache.get_or_init(|| prepared(resources, *kind, *mode, second));
                        let order = compare(left_key, right_key);
                        if order != Ordering::Equal {
                            return if *direction == SortDirection::Descending {
                                order.reverse()
                            } else {
                                order
                            };
                        }
                    }
                    Ordering::Equal
                };
                for crate::run::concepts::row_groups::schema::Group {
                    value: mut partition,
                    ..
                } in groups::ordered(partitions)
                {
                    partition.sort_by_key(|entry| u64::from(position.at(entry.row)).cast_signed());
                    for [previous, current] in partition.array_windows() {
                        current
                            .ranking
                            .step
                            .set(match compare_rows(current, previous) {
                                Ordering::Less => 0_u64.into(),
                                Ordering::Equal => 1_u64.into(),
                                Ordering::Greater => 2_u64.into(),
                            });
                    }
                    partition.sort_by(&mut compare_rows);
                    for (rank, entry) in partition.iter().enumerate() {
                        entry.ranking.rank.set(
                            u64::try_from(rank)
                                .map_err(|_overflow| OperatorFault::ShapeMismatch)?
                                .into(),
                        );
                    }
                }
                writer.append(input);
                writer.column(rankings.iter().map(|result| result.rank.get()).collect());
                writer.column(
                    rankings
                        .into_iter()
                        .map(|result| result.step.get())
                        .collect(),
                );
                Ok(())
            })
    }
}

item!(Order, OrderArguments);
