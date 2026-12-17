//! Group spellings by their interned identities and read fixed-width numeric keys once.
use super::interface::OrderedMatchGroupsServicePort;
use crate::kernels::concepts::columns::schema::{
    BoundCursors, INLINE_COLUMNS, OpenedColumn, OpenedColumns, Pick, ProjectedColumn,
};
use crate::observation::interface::ObservationServicePort;
use crate::operands::types::{AsOfBound, OutputColumn, Side};
use crate::operator_catalog::collections::operators::ordered_match::types::{
    FileScope, Input, Matches, NumericKey, OrderedKey, OrderedMatchRows, OrderedRow, Pairing,
    SignedWord,
};
use crate::operator_catalog::concepts::ordered_match_keys::interface::OrderedMatchKeysServicePort;
use crate::operator_catalog::concepts::ordered_match_keys::schema::{
    Key, KeyCell, KeyFields, OrderedKeyPart, SemanticKey,
};
use crate::operator_catalog::concepts::ordered_pair::interface::OrderedPairServicePort;
use crate::operator_catalog::concepts::paired_columns::interface::PairedColumnsServicePort as Paired;
use crate::operator_catalog::concepts::paired_columns::schema::{
    DeclaredFieldIndex, DeclaredFieldIndices, NamedField,
};
use crate::operator_catalog::concepts::paired_columns::schema::{LowOrdinal, RowNumbers};
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments;
use rustc_hash::FxHashMap;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{TextBytes, TextCount};
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::ShapeColumn;
use ryo_table::table::types::{CellKind, CellWord, ColumnName};
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;
use std::cell::RefCell;

/// Groups use the original inline key hash and visit order.
type Groups<'a, Cursor> = FxHashMap<Key<'a, Cursor>, Vec<OrderedRow>>;
/// Ordered row with a semantic comparison over the worker’s dictionary.
type CompositeKey<'a, Cursor> = OrderedKey<SemanticKey<'a, Cursor>>;

/// Validate all spelling groups before any row is emitted, including reserved aliases.
fn symbol_groups(
    groups: FxHashMap<CellWord, Matches>,
    dictionary: &Dictionary,
) -> Result<impl Iterator<Item = OrderedMatchRows>, OperatorFault> {
    let mut groups = groups
        .into_iter()
        .map(|(word, group)| {
            let bytes: &[u8] = TextBytes::from(&dictionary[LowOrdinal::from(word).0.into()]).into();
            (bytes, group)
        })
        .collect::<Vec<_>>();
    groups.sort_unstable_by(|first, second| first.0.cmp(second.0));
    // Reserved IDs can have identical bytes. They are one semantic group.
    groups.dedup_by(|later, earlier| {
        if earlier.0 != later.0 {
            return false;
        }
        earlier.1.left.append(&mut later.1.left);
        earlier.1.right.append(&mut later.1.right);
        true
    });
    for (_, group) in &mut groups {
        for side in [&mut group.left, &mut group.right] {
            side.sort_unstable();
            if side
                .windows(2)
                .any(|pair| matches!(pair,[first,second] if first.order == second.order))
            {
                return Err(OperatorFault::DuplicateOrder);
            }
        }
    }
    Ok(groups.into_iter().flat_map(|(_, group)| {
        let mut remaining = group.right.into_iter().peekable();
        group.left.into_iter().filter_map(move |point| {
            while remaining
                .next_if(|candidate| candidate.order <= point.order)
                .is_some()
            {}
            remaining.next().map(|matched| OrderedMatchRows {
                left: point.row,
                right: matched.row,
            })
        })
    }))
}

/// Return every right-hand tie at the selected nearest order.
fn nearest(order: SignedWord, right: &[OrderedRow], bound: AsOfBound) -> &[OrderedRow] {
    let lower = right.partition_point(|candidate| candidate.order < order);
    let upper = right.partition_point(|candidate| candidate.order <= order);
    let index = match bound {
        AsOfBound::After => Some(upper),
        AsOfBound::AtOrAfter => Some(lower),
        AsOfBound::Before => lower.checked_sub(1),
        AsOfBound::AtOrBefore => upper.checked_sub(1),
    };
    let Some(&OrderedRow { order: value, .. }) = index.and_then(|position| right.get(position))
    else {
        return &[];
    };
    let first = right.partition_point(|candidate| candidate.order < value);
    let last = right.partition_point(|candidate| candidate.order <= value);
    right.get(first..last).unwrap_or_default()
}

/// Bind each grouping kind against its own declared input schema.
fn key_kinds(shape: &Shape, keys: &[ColumnName]) -> Result<Vec<CellKind>, OperatorFault> {
    keys.iter()
        .map(|key| <&ShapeColumn>::try_from(NamedField(shape, key)).map(|column| column.kind))
        .collect()
}

/// Grouping and merging share one selection across all sessions on a worker.
#[derive(Clone)]
pub(super) struct GroupPolicy<I, K> {
    /// Shared across all matches in this worker.
    instruments: I,
    /// Key strategy selected before opening the worker.
    merger: K,
}

/// Active pair session binding worker policy to one paired-column loan.
pub(super) struct GroupSession<'a, I, K, S> {
    /// Configured instruments and key merger.
    policy: &'a GroupPolicy<I, K>,
    /// The active pair supplies its own projection recorder, readers and sink.
    session: &'a mut S,
}

/// Pair of bound input readers with inline per-side cursor caches.
pub(super) struct MatchInputs<'scan, R, Opened> {
    /// Left input reader bound for one `pair_rows` execution.
    left: &'scan R,
    /// Right input reader bound for one `pair_rows` execution.
    right: &'scan R,
    /// Inline per-side caches of opened column cursors.
    opened: Opened,
}

/// Bound inputs, output projection, and sink for one `pair_rows` execution.
pub(super) struct ActiveMatch<'a, 'scan, I, K, R, W, Cursor, Opened> {
    /// Configured instruments and key merger.
    policy: &'a GroupPolicy<I, K>,
    /// Bound input readers and inline per-side cursor caches.
    inputs: MatchInputs<'scan, R, Opened>,
    /// Output sink bound for one `pair_rows` execution.
    writer: &'a mut W,
    /// Validated projection columns in requested output order.
    picks: Vec<ProjectedColumn<Cursor>>,
}

/// Own the selected grouping policy between calls and lend it to each active pair.
#[derive(Clone)]
pub(super) struct OrderedMatchGroupsService<State>(State);

impl<I: Instruments, K: OrderedMatchKeysServicePort> OrderedMatchGroupsService<GroupPolicy<I, K>> {
    /// Install the caller's instruments.
    pub(super) const fn new(instruments: I, merger: K) -> Self {
        Self(GroupPolicy {
            instruments,
            merger,
        })
    }
}

impl<I: Instruments, K: OrderedMatchKeysServicePort> ObservationServicePort
    for OrderedMatchGroupsService<GroupPolicy<I, K>>
{
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.0.instruments
    }
}

impl<I: Instruments, K: OrderedMatchKeysServicePort> OrderedMatchGroupsServicePort
    for OrderedMatchGroupsService<GroupPolicy<I, K>>
{
    type Policy = GroupPolicy<I, K>;
    fn group_policy(&self) -> &Self::Policy {
        &self.0
    }
    type Pair<'a, 'scan, S>
        = OrderedMatchGroupsService<GroupSession<'a, I, K, S>>
    where
        Self: 'a,
        'scan: 'a,
        S: Paired<'scan, 0, Right = <S as Paired<'scan, 0>>::Left> + 'a;
}

impl<'a, I, K, S> From<(&'a GroupPolicy<I, K>, &'a mut S)>
    for OrderedMatchGroupsService<GroupSession<'a, I, K, S>>
{
    fn from((policy, session): (&'a GroupPolicy<I, K>, &'a mut S)) -> Self {
        Self(GroupSession { policy, session })
    }
}

/// Inline per-side cursor caches held on the active pair session so each column binds once.
type OpenedCursors<'scan, R> = [RefCell<OpenedColumns<<R as TableColumns>::Cursor<'scan>>>; 2];

impl<'scan, R: TableColumns>
    OrderedMatchGroupsService<MatchInputs<'scan, R, OpenedCursors<'scan, R>>>
{
    /// Reuse an already-opened column cursor on `side` without heap allocating for common widths.
    fn open_column(&self, side: Side, column: ColumnNumber) -> R::Cursor<'scan> {
        let [left_opened, right_opened] = &self.0.opened;
        let (rows, cache) = match side {
            Side::Left => (self.0.left, left_opened),
            Side::Right => (self.0.right, right_opened),
        };
        let mut opened = cache.borrow_mut();
        let used = usize::from(opened.len);
        for entry in opened.inline.iter().take(used).flatten() {
            if entry.column == column {
                return entry.cursor;
            }
        }
        if let Some(entry) = opened.overflow.iter().find(|entry| entry.column == column) {
            return entry.cursor;
        }
        let cursor = rows.column(column);
        let entry = OpenedColumn { column, cursor };
        if let Some(slot) = opened.inline.get_mut(used) {
            *slot = Some(entry);
            opened.len = (used + 1).into();
        } else {
            opened.overflow.push(entry);
        }
        cursor
    }

    /// Bind declared key columns in order using inline storage for common widths.
    fn open_columns(&self, side: Side, columns: &[ColumnNumber]) -> BoundCursors<R::Cursor<'scan>> {
        let Some((&first, rest)) = columns.split_first() else {
            return BoundCursors::Empty;
        };
        if columns.len() > INLINE_COLUMNS {
            return BoundCursors::Wide(
                columns
                    .iter()
                    .map(|&column| self.open_column(side, column))
                    .collect(),
            );
        }
        let mut slots = [self.open_column(side, first); INLINE_COLUMNS];
        for (slot, &column) in slots.iter_mut().skip(1).zip(rest) {
            *slot = self.open_column(side, column);
        }
        BoundCursors::Short {
            slots,
            width: columns.len().into(),
        }
    }

    /// Validate and open every requested projection column in output order.
    fn bind_projection(
        &self,
        left: &Input<'_>,
        right: &Input<'_>,
        output: &[OutputColumn],
    ) -> Result<Vec<ProjectedColumn<R::Cursor<'scan>>>, OperatorFault> {
        let mut picks = Vec::with_capacity(output.len());
        for column in output {
            let (shape, rows) = match column.side {
                Side::Left => (left.shape, self.0.left),
                Side::Right => (right.shape, self.0.right),
            };
            let at = ColumnNumber::from(DeclaredFieldIndex::try_from((shape, &column.column))?);
            let kind = rows.kind(at);
            let cursor = self.open_column(column.side, at);
            let source = match column.side {
                Side::Left => Pick::Left(cursor),
                Side::Right => Pick::Right(cursor),
            };
            picks.push(ProjectedColumn { kind, source });
        }
        Ok(picks)
    }

    /// Validate the order column before reading the first point on `side`.
    fn points(
        &self,
        side: Side,
        input: &Input<'_>,
    ) -> Result<impl Iterator<Item = OrderedRow> + use<'scan, R>, OperatorFault> {
        let rows = match side {
            Side::Left => self.0.left,
            Side::Right => self.0.right,
        };
        let position =
            ColumnNumber::from(DeclaredFieldIndex::try_from((input.shape, input.order))?);
        if rows.kind(position) != CellKind::Number {
            return Err(OperatorFault::ShapeMismatch);
        }
        let order = self.open_column(side, position);
        Ok(
            RowNumbers::try_from(rows.rows())?.map(move |row| OrderedRow {
                order: SignedWord(u64::from(order.at(row)).cast_signed()),
                row,
            }),
        )
    }

    /// Pack the signed lexicographic order of two numeric columns into one sortable scalar.
    fn numeric_pair(
        &self,
        side: Side,
        input: &Input<'_>,
        columns: [ColumnNumber; 2],
    ) -> Result<Vec<OrderedKey<NumericKey>>, OperatorFault> {
        let rows = match side {
            Side::Left => self.0.left,
            Side::Right => self.0.right,
        };
        let rows_len = usize::from(rows.rows());
        let [first, second] = columns.map(|column| self.open_column(side, column));
        let biased = |word| u128::from(u64::from(word) ^ i64::MIN.cast_unsigned());
        let mut ordered = Vec::with_capacity(rows_len);
        for point in self.points(side, input)? {
            let key = NumericKey(
                (biased(first.at(point.row)) << u64::BITS) | biased(second.at(point.row)),
            );
            ordered.push(OrderedKey { key, point });
        }
        ordered.sort_unstable();
        Ok(ordered)
    }

    /// Gather order points by symbol identity before sorting the distinct spellings.
    fn symbols(
        &self,
        side: Side,
        input: &Input<'_>,
        column: ColumnNumber,
        ceiling: TextCount,
        groups: &mut FxHashMap<CellWord, Matches>,
    ) -> Result<(), OperatorFault> {
        let words = self.open_column(side, column);
        for point in self.points(side, input)? {
            let word = words.at(point.row);
            if u64::from(word) >= u64::from(ceiling) {
                return Err(OperatorFault::ShapeMismatch);
            }
            let entry = groups.entry(word).or_default();
            match side {
                Side::Left => entry.left.push(point),
                Side::Right => entry.right.push(point),
            }
        }
        Ok(())
    }

    /// Resolve a single grouping column once per input row. Dictionary bytes are borrowed.
    fn single_key<'d>(
        &self,
        side: Side,
        input: &Input<'_>,
        column: ColumnNumber,
        kind: CellKind,
        dictionary: &'d Dictionary,
    ) -> Result<Vec<OrderedKey<OrderedKeyPart<'d>>>, OperatorFault> {
        let rows = match side {
            Side::Left => self.0.left,
            Side::Right => self.0.right,
        };
        let rows_len = usize::from(rows.rows());
        let cursor = self.open_column(side, column);
        let mut ordered = Vec::with_capacity(rows_len);
        for point in self.points(side, input)? {
            let word = cursor.at(point.row);
            let key = OrderedKeyPart::try_from(KeyCell(dictionary, kind, word))?;
            ordered.push(OrderedKey { key, point });
        }
        ordered.sort_unstable();
        Ok(ordered)
    }
}

impl<'scan, I: Instruments, K: OrderedMatchKeysServicePort, R: TableColumns, W: RowWriteServicePort>
    OrderedMatchGroupsService<
        ActiveMatch<'_, 'scan, I, K, R, W, R::Cursor<'scan>, OpenedCursors<'scan, R>>,
    >
{
    /// Write every matched pair using the bound output projection.
    fn emit_pairs(self, iter: impl IntoIterator<Item = OrderedMatchRows>) {
        let ActiveMatch { writer, picks, .. } = self.0;
        for OrderedMatchRows {
            left: left_row,
            right: right_row,
        } in iter
        {
            writer.project_row(ProjectedRow {
                kinds: picks.iter().map(|column| column.kind),
                values: picks.iter().map(|column| match &column.source {
                    Pick::Left(cursor) => cursor.at(left_row),
                    Pick::Right(cursor) => cursor.at(right_row),
                }),
            });
        }
    }

    /// Consume composite grouping keys on both sides and project each merged pair.
    fn consume_composite(
        self,
        left: &Input<'_>,
        right: &Input<'_>,
        left_ids: &[ColumnNumber],
        right_ids: &[ColumnNumber],
        dictionary: &Dictionary,
        kinds: &[CellKind],
    ) -> Result<(), OperatorFault> {
        let ActiveMatch {
            policy,
            inputs,
            writer,
            picks,
        } = self.0;
        let reader = OrderedMatchGroupsService(inputs);
        let left_keys = reader.open_columns(Side::Left, left_ids);
        let right_keys = reader.open_columns(Side::Right, right_ids);
        let left_bound = left_keys.as_ref();
        let right_bound = right_keys.as_ref();
        let mut left_points: Vec<CompositeKey<'_, R::Cursor<'scan>>> =
            Vec::with_capacity(usize::from(reader.0.left.rows()));
        for point in reader.points(Side::Left, left)? {
            let key = SemanticKey::try_from(KeyFields {
                key: Key {
                    columns: left_bound,
                    row: point.row,
                },
                symbols: dictionary,
                kinds,
            })?;
            left_points.push(OrderedKey { key, point });
        }
        left_points.sort_unstable();
        let mut right_points: Vec<CompositeKey<'_, R::Cursor<'scan>>> =
            Vec::with_capacity(usize::from(reader.0.right.rows()));
        for point in reader.points(Side::Right, right)? {
            let key = SemanticKey::try_from(KeyFields {
                key: Key {
                    columns: right_bound,
                    row: point.row,
                },
                symbols: dictionary,
                kinds,
            })?;
            right_points.push(OrderedKey { key, point });
        }
        right_points.sort_unstable();
        let merged = policy.merger.merge_keys(&left_points, &right_points)?;
        OrderedMatchGroupsService(ActiveMatch {
            policy,
            inputs: reader.0,
            writer,
            picks,
        })
        .emit_pairs(merged);
        Ok(())
    }

    /// Partition both as-of inputs by raw equality words and emit nearest peers.
    fn match_nearest(
        self,
        left: &Input<'_>,
        right: &Input<'_>,
        bound: AsOfBound,
        excluded: FileScope<'_>,
    ) -> Result<(), OperatorFault> {
        let ActiveMatch {
            inputs,
            writer,
            picks,
            ..
        } = self.0;
        let reader = OrderedMatchGroupsService(inputs);
        let left_ids = Vec::from(DeclaredFieldIndices::try_from((left.shape, left.keys))?);
        let left_keys = reader.open_columns(Side::Left, &left_ids);
        let mut left_groups: Groups<'_, R::Cursor<'scan>> = Groups::default();
        for point in reader.points(Side::Left, left)? {
            let key = Key {
                columns: left_keys.as_ref(),
                row: point.row,
            };
            left_groups.entry(key).or_default().push(point);
        }
        let right_ids = Vec::from(DeclaredFieldIndices::try_from((right.shape, right.keys))?);
        let right_keys = reader.open_columns(Side::Right, &right_ids);
        let mut right_groups: Groups<'_, R::Cursor<'scan>> = Groups::default();
        let filter = if let FileScope::Excluding(files) = excluded {
            let Some((kind, cursor)) =
                right_ids
                    .iter()
                    .zip(right_keys.as_ref())
                    .find_map(|(&id, &cursor)| {
                        let kind = reader.0.right.kind(id);
                        matches!(kind, CellKind::File | CellKind::Node).then_some((kind, cursor))
                    })
            else {
                return Ok(());
            };
            Some((files, kind, cursor))
        } else {
            None
        };
        for point in reader.points(Side::Right, right)? {
            if filter.is_some_and(|(files, kind, cursor)| {
                let value = u64::from(cursor.at(point.row));
                let home = if kind == CellKind::Node {
                    value >> u32::BITS
                } else {
                    value
                };
                value == u64::MAX || files.contains(&home.into())
            }) {
                continue;
            }
            let key = Key {
                columns: right_keys.as_ref(),
                row: point.row,
            };
            right_groups.entry(key).or_default().push(point);
        }
        for (left_rows, mut right_rows) in left_groups
            .into_iter()
            .filter_map(|(key, rows)| right_groups.remove(&key).map(|peers| (rows, peers)))
        {
            right_rows.sort_unstable();
            for OrderedMatchRows {
                left: left_row,
                right: right_row,
            } in nearest_pairs(&left_rows, &right_rows, bound)
            {
                writer.project_row(ProjectedRow {
                    kinds: picks.iter().map(|column| column.kind),
                    values: picks.iter().map(|column| match &column.source {
                        Pick::Left(cursor) => cursor.at(left_row),
                        Pick::Right(cursor) => cursor.at(right_row),
                    }),
                });
            }
        }
        Ok(())
    }
}

impl<'scan, I: Instruments, K: OrderedMatchKeysServicePort, S> OrderedPairServicePort
    for OrderedMatchGroupsService<GroupSession<'_, I, K, S>>
where
    S: Paired<'scan, 0, Right = <S as Paired<'scan, 0>>::Left>,
{
    fn pair_rows(
        &mut self,
        left: &Input<'_>,
        right: &Input<'_>,
        output: &[OutputColumn],
        pairing: Pairing<'_>,
        excluded: FileScope<'_>,
    ) -> Result<(), OperatorFault> {
        if left.keys.len() != right.keys.len() {
            return Err(OperatorFault::ShapeMismatch);
        }
        let kit = self.0.session.recorder();
        let (left_rows, right_rows, _, writer) = self.0.session.active_pair();
        let reader = OrderedMatchGroupsService(MatchInputs {
            left: left_rows,
            right: right_rows,
            opened: [
                RefCell::new(OpenedColumns::default()),
                RefCell::new(OpenedColumns::default()),
            ],
        });
        let picks = kit.measure_result(
            concat!(module_path!(), stringify!(::bind_projection)).into(),
            || reader.bind_projection(left, right, output),
        )?;
        let policy = self.0.policy;
        let finish = |inputs| {
            OrderedMatchGroupsService(ActiveMatch {
                policy,
                inputs,
                writer,
                picks,
            })
        };
        match pairing {
            Pairing::Consume(dictionary) => policy.instruments.measure_result(
                concat!(module_path!(), stringify!(::consume_inputs)).into(),
                || {
                    let kinds = key_kinds(left.shape, left.keys)?;
                    if kinds != key_kinds(right.shape, right.keys)? {
                        return Err(OperatorFault::ShapeMismatch);
                    }
                    let left_ids =
                        Vec::from(DeclaredFieldIndices::try_from((left.shape, left.keys))?);
                    let right_ids =
                        Vec::from(DeclaredFieldIndices::try_from((right.shape, right.keys))?);
                    let merger = &policy.merger;
                    match (left_ids.as_slice(), right_ids.as_slice(), kinds.as_slice()) {
                        ([left_key], [right_key], [CellKind::Symbol]) => {
                            let mut groups = FxHashMap::default();
                            let ceiling = TextCount::from(dictionary);
                            reader.symbols(Side::Left, left, *left_key, ceiling, &mut groups)?;
                            reader.symbols(Side::Right, right, *right_key, ceiling, &mut groups)?;
                            finish(reader.0).emit_pairs(symbol_groups(groups, dictionary)?);
                        }
                        ([left_key], [right_key], [kind]) => {
                            let left_points = reader.single_key(
                                Side::Left,
                                left,
                                *left_key,
                                *kind,
                                dictionary,
                            )?;
                            let right_points = reader.single_key(
                                Side::Right,
                                right,
                                *right_key,
                                *kind,
                                dictionary,
                            )?;
                            finish(reader.0)
                                .emit_pairs(merger.merge_keys(&left_points, &right_points)?);
                        }
                        (
                            [left_a, left_b],
                            [right_a, right_b],
                            [CellKind::Number, CellKind::Number],
                        ) => {
                            let left_points =
                                reader.numeric_pair(Side::Left, left, [*left_a, *left_b])?;
                            let right_points =
                                reader.numeric_pair(Side::Right, right, [*right_a, *right_b])?;
                            finish(reader.0)
                                .emit_pairs(merger.merge_keys(&left_points, &right_points)?);
                        }
                        _ => finish(reader.0).consume_composite(
                            left, right, &left_ids, &right_ids, dictionary, &kinds,
                        )?,
                    }
                    Ok(())
                },
            )?,
            Pairing::Nearest(bound) => {
                finish(reader.0).match_nearest(left, right, bound, excluded)?;
            }
        }
        Ok(())
    }
}

/// Yield nearest peers in the original left row order.
fn nearest_pairs<'a>(
    left: &'a [OrderedRow],
    right: &'a [OrderedRow],
    bound: AsOfBound,
) -> impl Iterator<Item = OrderedMatchRows> + 'a {
    left.iter().flat_map(move |position| {
        nearest(position.order, right, bound)
            .iter()
            .map(move |peer| OrderedMatchRows {
                left: position.row,
                right: peer.row,
            })
    })
}
