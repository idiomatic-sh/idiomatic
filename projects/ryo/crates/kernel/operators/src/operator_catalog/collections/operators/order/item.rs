//! Catalog and execution behavior for the order operator.
use super::types::{Key, ResolvedBytes, SortBytes, SortText};
use crate::compare::types::NaturalKey;
use crate::file_resources::interface::FileResourcesServicePort as _;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::order_kernel::interface::OrderKernelServicePort;
use crate::kernels::concepts::unary::interface::UnaryServicePort;
use crate::operands::types::{OrderKind, SortDirection, StepInputs};
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
use crate::operator_catalog::concepts::paired_columns::schema::{
    DeclaredFieldIndex, DeclaredFieldIndices, ExtendedFields,
};
use crate::operator_catalog::concepts::paired_columns::schema::{InputShapes, RowNumbers};
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OrderArguments;
use crate::run::concepts::group_keys::interface::GroupKeysServicePort as _;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use crate::run::concepts::row_groups::schema::{Group, Groups};
use instrumentation::Instruments as _;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, Count, RowCount, RowNumber, ShapeColumn};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_write::interface::TableWriteServicePort;
use std::cell::{Cell, OnceCell};
use std::cmp::Ordering;

/// The input steps read by this call, in written order.
fn inputs(arguments: &OrderArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &OrderArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(Shape::from(ExtendedFields(
        <&Shape>::try_from(InputShapes(shapes))?,
        [
            ShapeColumn {
                name: arguments.rank.clone(),
                kind: CellKind::Number,
            },
            ShapeColumn {
                name: arguments.step.clone(),
                kind: CellKind::Number,
            },
        ],
    )))
}

/// Materialize a non-null sort operand after resolving its file-local bytes.
fn text_key(how: OrderKind, word: CellWord, bytes: ResolvedBytes) -> Key {
    match how {
        OrderKind::Text => Key::Text(SortBytes(bytes.0.into())),
        OrderKind::Natural | OrderKind::NaturalFolded => {
            let original = SortText(String::from_utf8_lossy(&bytes.0).into());
            if how == OrderKind::NaturalFolded {
                Key::Folded {
                    lower: SortText(original.0.to_lowercase().into()),
                    original,
                }
            } else {
                Key::Natural(original)
            }
        }
        OrderKind::Number => Key::Number(u64::from(word).cast_signed().into()),
    }
}

/// Apply the declared direction to the first differing operand.
fn directed(order: Ordering, direction: SortDirection) -> Ordering {
    if direction == SortDirection::Descending {
        order.reverse()
    } else {
        order
    }
}

/// Allocate the lazy operand slots without overflowing on wide orders.
fn comparison_cache(rows: RowCount, columns: Count) -> Result<Vec<OnceCell<Key>>, OperatorFault> {
    let slots = usize::from(rows)
        .checked_mul(usize::from(columns))
        .ok_or(OperatorFault::ShapeMismatch)?;
    Ok(std::iter::repeat_with(OnceCell::new).take(slots).collect())
}

/// Encode a row's relative position against its predecessor.
fn step_code(order: Ordering) -> CellWord {
    match order {
        Ordering::Less => 0_u64.into(),
        Ordering::Equal => 1_u64.into(),
        Ordering::Greater => 2_u64.into(),
    }
}

/// Assign the final sorted positions while retaining input order for publication.
fn record_ranks(partition: &[Entry<'_>]) -> Result<(), OperatorFault> {
    for (rank, entry) in partition.iter().enumerate() {
        entry.ranking.rank.set(
            u64::try_from(rank)
                .map_err(|_overflow| OperatorFault::ShapeMismatch)?
                .into(),
        );
    }
    Ok(())
}

/// Compare the same character and decimal runs as a bound natural comparison.
fn natural_cmp(left: &SortText, right: &SortText) -> Ordering {
    NaturalKey(&left.0).cmp(&NaturalKey(&right.0))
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

/// Rank and change from the previous physical position within the same partition.
struct Ranking {
    /// Zero-based sort rank.
    rank: Cell<CellWord>,
    /// Less, equal or greater encoded as 0, 1 or 2 respectively.
    step: Cell<CellWord>,
}

impl Default for Ranking {
    fn default() -> Self {
        Self {
            rank: Cell::new(0_u64.into()),
            step: Cell::new(2_u64.into()),
        }
    }
}

/// Sort one row using the comparison cache and write ordinal values back to original input order.
#[derive(Clone, Copy)]
struct Entry<'a> {
    /// Actual row in the borrowed table.
    row: RowNumber,
    /// One lazily resolved operand per comparison column.
    cached: &'a [OnceCell<Key>],
    /// Destination slots borrowed from the output ranks array.
    ranking: &'a Ranking,
}

impl<'scan, Session> OrderKernelServicePort for Session
where
    Session: UnaryServicePort<'scan>,
    Session::Writer: TableWriteServicePort,
{
    type Arguments = OrderArguments;
    /// Compute per-partition rank and change in positional order, then emit rows in source order.
    fn order(&mut self, arguments: &OrderArguments, shape: &Shape) -> Result<(), OperatorFault> {
        let owner = self.worker();
        let grouping = owner.row_groups();
        let io = self.active_io();
        let resources = io.resources;
        let source = io.source;
        // Resolve only non-identical words against this file's symbols and paths.
        let mut prepared = |kind: CellKind, how: OrderKind, word: CellWord| -> Key {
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
                    <&[u8]>::from(TextBytes::from(&resources.symbols()[id.into()])).to_vec()
                }
                CellKind::File => <&[u8]>::from(resources.path(word)).to_vec(),
                CellKind::Number => number.cast_signed().to_string().into_bytes(),
                CellKind::Node | CellKind::Flag | CellKind::Span => number.to_string().into_bytes(),
            };
            text_key(how, word, ResolvedBytes(bytes))
        };
        owner.operation_observer().measure(
            concat!(module_path!(), stringify!(::run)).into(),
            || {
                let projection = DeclaredFieldIndices::try_from((shape, arguments.keys.as_slice()))?;
                let keys = source.cursors(&Vec::from(projection));
                let position_field = DeclaredFieldIndex::try_from((shape, &arguments.position))?;
                let position = source.column(ColumnNumber::from(position_field));
                let mut comparisons = Vec::with_capacity(arguments.by.len());
                for comparison in &arguments.by {
                    let id = ColumnNumber::from(DeclaredFieldIndex::try_from((shape, &comparison.column))?);
                    comparisons.push((
                        source.column(id),
                        source.kind(id),
                        comparison.kind,
                        comparison.direction,
                    ));
                }
                let length = usize::from(source.rows());
                let cached_keys = comparison_cache(source.rows(), comparisons.len().into())?;
                let mut caches = cached_keys.chunks(comparisons.len().max(1));
                let rankings = Vec::from_iter(std::iter::repeat_with(Ranking::default).take(length));
                let projected = <<Session::Worker as GroupWorkerServicePort>::Groups as RowGroupsServicePort>::Keys::from((grouping, &keys));
                let mut partitions = Groups::<Vec<Entry<'_>>>::default();
                for (row, ranking) in RowNumbers::try_from(source.rows())?.zip(&rankings) {
                    let ordinal = projected.position(&mut partitions, row);
                    grouping.data(&mut partitions, ordinal)?.push(Entry {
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
                            left_cache.get_or_init(|| prepared(*kind, *mode, first));
                        let right_key =
                            right_cache.get_or_init(|| prepared(*kind, *mode, second));
                        let order = compare(left_key, right_key);
                        if order != Ordering::Equal {
                            return directed(order, *direction);
                        }
                    }
                    Ordering::Equal
                };
                for Group {
                    value: mut partition,
                    ..
                } in partitions
                {
                    partition.sort_by_key(|entry| u64::from(position.at(entry.row)).cast_signed());
                    for [previous, current] in partition.array_windows() {
                        let step = step_code(compare_rows(current, previous));
                        current.ranking.step.set(step);
                    }
                    partition.sort_by(&mut compare_rows);
                    record_ranks(&partition)?;
                }

                RowWriteServicePort::append(io.writer, source.batches(), source.rows());
                let ranks = rankings.iter().map(|row| row.rank.get()).collect();
                io.writer.column(ranks);
                let steps = rankings.into_iter().map(|row| row.step.get()).collect();
                io.writer.column(steps);
                Ok(())
            },
        )
    }
}

item!(OrderItem, Order, OrderArguments);
