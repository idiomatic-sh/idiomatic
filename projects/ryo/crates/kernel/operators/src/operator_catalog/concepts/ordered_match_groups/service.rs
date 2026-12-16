//! Group spellings by their interned identities and read fixed-width numeric keys once.
use super::interface::OrderedMatchGroupsServicePort;
use crate::kernels::concepts::columns::schema::{OpenedColumns, Pick, ProjectedColumn};
use crate::operands::types::{AsOfBound, OutputColumn, Side};
use crate::operator_catalog::collections::operators::ordered_match::types::{
    FileScope, Input, Matches, NumericKey, OrderedKey, OrderedMatchRows, OrderedRow, Pairing,
    SignedWord,
};
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::columns::interface::ColumnsServicePort as Paired;
use crate::operator_catalog::concepts::columns::schema::{
    DeclaredFieldIndex, DeclaredFieldIndices, NamedField,
};
use crate::operator_catalog::concepts::columns::schema::{LowOrdinal, RowNumbers};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::ordered_match_keys::interface::OrderedMatchKeysServicePort;
use crate::operator_catalog::concepts::ordered_match_keys::schema::{
    Key, KeyCell, KeyFields, Part, SemanticKey,
};
use crate::operator_catalog::concepts::ordered_pair::interface::OrderedPairServicePort;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments;
use rustc_hash::FxHashMap;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{TextBytes, TextCount};
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::ShapeColumn;
use ryo_table::table::types::{CellKind, CellWord, ColumnName};
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;

/// One input, with the same opened physical columns used by its output projection.
struct OrderedSource<'a, 'scan, R: TableColumns> {
    /// The reader selected for this side.
    rows: &'scan R,
    /// Source-specific column declarations.
    input: &'a Input<'a>,
    /// Cursors opened for projection are reused for order and key reads.
    opened: &'a mut OpenedColumns<R::Cursor<'scan>>,
}

/// Groups use the original inline key hash and visit order.
type Groups<'a, Cursor> = FxHashMap<Key<'a, Cursor>, Vec<OrderedRow>>;
/// Ordered row with a semantic comparison over the worker’s dictionary.
type CompositeKey<'a, Cursor> = OrderedKey<SemanticKey<'a, Cursor>>;

impl<'a, 'scan, R: TableColumns> OrderedSource<'a, 'scan, R> {
    /// Keep the columns already opened for projection when reading grouping keys.
    pub(super) const fn with(
        rows: &'scan R,
        input: &'a Input<'a>,
        opened: &'a mut OpenedColumns<R::Cursor<'scan>>,
    ) -> Self {
        Self {
            rows,
            input,
            opened,
        }
    }
    /// Validate the order column before reading the first point.
    fn points(self) -> Result<impl Iterator<Item = OrderedRow> + use<'scan, R>, OperatorFault> {
        let position = ColumnNumber::from(DeclaredFieldIndex::try_from((
            self.input.shape,
            self.input.order,
        ))?);
        if self.rows.kind(position) != CellKind::Number {
            return Err(OperatorFault::ShapeMismatch);
        }
        let order = self.rows.open_column(self.opened, position);
        Ok(
            RowNumbers::try_from(self.rows.rows())?.map(move |row| OrderedRow {
                order: SignedWord(u64::from(order.at(row)).cast_signed()),
                row,
            }),
        )
    }

    /// Pack the signed lexicographic order of two numeric columns into one sortable scalar.
    fn numeric_pair(
        self,
        columns: [ColumnNumber; 2],
    ) -> Result<Vec<OrderedKey<NumericKey>>, OperatorFault> {
        let [first, second] = columns.map(|column| self.rows.open_column(self.opened, column));
        let biased = |word| u128::from(u64::from(word) ^ i64::MIN.cast_unsigned());
        let mut ordered = Vec::with_capacity(usize::from(self.rows.rows()));
        for point in self.points()? {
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
        self,
        column: ColumnNumber,
        ceiling: TextCount,
        side: Side,
        groups: &mut FxHashMap<CellWord, Matches>,
    ) -> Result<(), OperatorFault> {
        let words = self.rows.open_column(self.opened, column);
        for point in self.points()? {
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
    fn single_key(
        self,
        column: ColumnNumber,
        kind: CellKind,
        dictionary: &Dictionary,
    ) -> Result<Vec<OrderedKey<Part<'_>>>, OperatorFault> {
        let cursor = self.rows.open_column(self.opened, column);
        let mut ordered = Vec::with_capacity(usize::from(self.rows.rows()));
        for point in self.points()? {
            let word = cursor.at(point.row);
            let key = Part::try_from(KeyCell(dictionary, kind, word))?;
            ordered.push(OrderedKey { key, point });
        }
        ordered.sort_unstable();
        Ok(ordered)
    }

    /// Composite keys refer to their original row. Key width does not change row storage.
    fn composite_keys<'b>(
        self,
        bound: &'b [R::Cursor<'scan>],
        dictionary: &'b Dictionary,
        kinds: &'b [CellKind],
    ) -> Result<Vec<CompositeKey<'b, R::Cursor<'scan>>>, OperatorFault> {
        let mut ordered = Vec::with_capacity(usize::from(self.rows.rows()));
        for point in self.points()? {
            let key = SemanticKey::try_from(KeyFields {
                key: Key {
                    columns: bound,
                    row: point.row,
                },
                symbols: dictionary,
                kinds,
            })?;
            ordered.push(OrderedKey { key, point });
        }
        ordered.sort_unstable();
        Ok(ordered)
    }

    /// Partition an as-of input by raw equality words, retaining the original group traversal.
    fn groups<'b>(
        self,
        columns: &[ColumnNumber],
        bound: &'b [R::Cursor<'scan>],
        excluded: FileScope<'_>,
    ) -> Result<Groups<'b, R::Cursor<'scan>>, OperatorFault> {
        let mut groups = Groups::default();
        let filter = if let FileScope::Excluding(files) = excluded {
            let Some((kind, cursor)) = columns.iter().zip(bound).find_map(|(&id, &cursor)| {
                let kind = self.rows.kind(id);
                matches!(kind, CellKind::File | CellKind::Node).then_some((kind, cursor))
            }) else {
                return Ok(groups);
            };
            Some((files, kind, cursor))
        } else {
            None
        };
        for point in self.points()? {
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
                columns: bound,
                row: point.row,
            };
            groups.entry(key).or_default().push(point);
        }
        Ok(groups)
    }
}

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

/// Group ordered rows with the observer selected by the caller.
#[derive(Clone)]
pub(super) struct OrderedMatchGroupsService<I, K> {
    /// Shared across all matches in this worker.
    instruments: I,
    /// Key strategy selected before opening the worker.
    merger: K,
}
impl<I: Instruments, K: OrderedMatchKeysServicePort> OrderedMatchGroupsService<I, K> {
    /// Install the caller's instruments.
    pub(super) const fn new(instruments: I, merger: K) -> Self {
        Self {
            instruments,
            merger,
        }
    }
}
impl<I: Instruments, K: OrderedMatchKeysServicePort> ObservationServicePort
    for OrderedMatchGroupsService<I, K>
{
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.instruments
    }
}
impl<I: Instruments, K: OrderedMatchKeysServicePort> OrderedMatchGroupsServicePort
    for OrderedMatchGroupsService<I, K>
{
    type Policy = Self;
    fn group_policy(&self) -> &Self {
        self
    }
    type Pair<'a, 'scan, S>
        = OrderedPairService<'a, I, K, S>
    where
        Self: 'a,
        'scan: 'a,
        S: Paired<'scan, 0, Right = <S as Paired<'scan, 0>>::Left> + 'a;
}

/// Publish the selected columns for one pair of physical rows.
struct PairProjection<'w, W, C> {
    /// The output selected by the caller.
    writer: &'w mut W,
    /// Projection columns in the requested order.
    picks: Vec<ProjectedColumn<C>>,
}

impl<'w, W: RowWriteServicePort, C> PairProjection<'w, W, C> {
    /// Bind projection order and its writer before the merger yields rows.
    pub(super) fn new<'a, 'scan, I: Instruments, R: TableColumns<Cursor<'scan> = C>>(
        kit: &I,
        writer: &'w mut W,
        lhs: &mut OrderedSource<'a, 'scan, R>,
        rhs: &mut OrderedSource<'a, 'scan, R>,
        output: &[OutputColumn],
    ) -> Result<Self, OperatorFault> {
        let picks = kit.measure_result(
            concat!(module_path!(), stringify!(::bind_projection)).into(),
            || {
                let mut picks = Vec::with_capacity(output.len());
                for column in output {
                    let selected = match column.side {
                        Side::Left => &mut *lhs,
                        Side::Right => &mut *rhs,
                    };
                    let at = ColumnNumber::from(DeclaredFieldIndex::try_from((
                        selected.input.shape,
                        &column.column,
                    ))?);
                    let kind = selected.rows.kind(at);
                    let cursor = selected.rows.open_column(selected.opened, at);
                    let source = match column.side {
                        Side::Left => Pick::Left(cursor),
                        Side::Right => Pick::Right(cursor),
                    };
                    picks.push(ProjectedColumn { kind, source });
                }
                Ok::<_, OperatorFault>(picks)
            },
        )?;
        Ok(Self { writer, picks })
    }
}
impl<W: RowWriteServicePort, C: ColumnReadServicePort> Extend<OrderedMatchRows>
    for PairProjection<'_, W, C>
{
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = OrderedMatchRows>,
    {
        for OrderedMatchRows {
            left: left_row,
            right: right_row,
        } in iter
        {
            self.writer.project_row(ProjectedRow {
                kinds: self.picks.iter().map(|column| column.kind),
                values: self.picks.iter().map(|column| match &column.source {
                    Pick::Left(cursor) => cursor.at(left_row),
                    Pick::Right(cursor) => cursor.at(right_row),
                }),
            });
        }
    }
}
/// One loan of the selected matcher and the caller's bound columns.
pub(super) struct OrderedPairService<'a, I, K, S> {
    /// Grouping spans belong to the worker that selected the merge strategy.
    instruments: &'a I,
    /// Borrow the strategy for this scan without cloning its state.
    merger: &'a K,
    /// The column session supplies its own projection recorder, readers and sink.
    session: &'a mut S,
}

impl<'a, I: Instruments, K: OrderedMatchKeysServicePort, S> OrderedPairService<'a, I, K, S> {
    /// Lend the selected worker dependencies to one open column session.
    pub(super) const fn new(instruments: &'a I, merger: &'a K, session: &'a mut S) -> Self {
        Self {
            instruments,
            merger,
            session,
        }
    }
}

impl<'a, I: Instruments, K: OrderedMatchKeysServicePort, S>
    From<(&'a OrderedMatchGroupsService<I, K>, &'a mut S)> for OrderedPairService<'a, I, K, S>
{
    fn from((owner, session): (&'a OrderedMatchGroupsService<I, K>, &'a mut S)) -> Self {
        Self::new(owner.operation_observer(), &owner.merger, session)
    }
}

impl<'scan, I: Instruments, K: OrderedMatchKeysServicePort, S> OrderedPairServicePort
    for OrderedPairService<'_, I, K, S>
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
        let mut left_opened = OpenedColumns::default();
        let mut right_opened = OpenedColumns::default();
        let kit = self.session.recorder();
        let active = self.session.active_pair();
        let mut lhs = OrderedSource::with(active.left, left, &mut left_opened);
        let mut rhs = OrderedSource::with(active.right, right, &mut right_opened);
        let mut projection = PairProjection::new(kit, active.writer, &mut lhs, &mut rhs, output)?;
        match pairing {
            Pairing::Consume(dictionary) => self.instruments.measure_result(
                concat!(module_path!(), stringify!(::consume_inputs)).into(),
                || {
                    let merger = self.merger;
                    let kinds = key_kinds(left.shape, left.keys)?;
                    if kinds != key_kinds(right.shape, right.keys)? {
                        return Err(OperatorFault::ShapeMismatch);
                    }
                    let left_ids =
                        Vec::from(DeclaredFieldIndices::try_from((left.shape, left.keys))?);
                    let right_ids =
                        Vec::from(DeclaredFieldIndices::try_from((right.shape, right.keys))?);
                    match (left_ids.as_slice(), right_ids.as_slice(), kinds.as_slice()) {
                        ([left_key], [right_key], [CellKind::Symbol]) => {
                            let mut groups = FxHashMap::default();
                            let ceiling = TextCount::from(dictionary);
                            lhs.symbols(*left_key, ceiling, Side::Left, &mut groups)?;
                            rhs.symbols(*right_key, ceiling, Side::Right, &mut groups)?;
                            projection.extend(symbol_groups(groups, dictionary)?);
                        }
                        ([left_key], [right_key], [kind]) => {
                            let left_points = lhs.single_key(*left_key, *kind, dictionary)?;
                            let right_points = rhs.single_key(*right_key, *kind, dictionary)?;
                            projection.extend(merger.merge_keys(&left_points, &right_points)?);
                        }
                        (
                            [left_a, left_b],
                            [right_a, right_b],
                            [CellKind::Number, CellKind::Number],
                        ) => {
                            let left_points = lhs.numeric_pair([*left_a, *left_b])?;
                            let right_points = rhs.numeric_pair([*right_a, *right_b])?;
                            projection.extend(merger.merge_keys(&left_points, &right_points)?);
                        }
                        _ => {
                            let left_keys = lhs.rows.bind_columns(lhs.opened, &left_ids);
                            let right_keys = rhs.rows.bind_columns(rhs.opened, &right_ids);
                            let left_points =
                                lhs.composite_keys(left_keys.as_ref(), dictionary, &kinds)?;
                            let right_points =
                                rhs.composite_keys(right_keys.as_ref(), dictionary, &kinds)?;
                            projection.extend(merger.merge_keys(&left_points, &right_points)?);
                        }
                    }
                    Ok(())
                },
            )?,
            Pairing::Nearest(bound) => {
                let left_ids = Vec::from(DeclaredFieldIndices::try_from((left.shape, left.keys))?);
                let left_keys = lhs.rows.bind_columns(lhs.opened, &left_ids);
                let left_groups = lhs.groups(&left_ids, left_keys.as_ref(), FileScope::All)?;
                let right_ids =
                    Vec::from(DeclaredFieldIndices::try_from((right.shape, right.keys))?);
                let right_keys = rhs.rows.bind_columns(rhs.opened, &right_ids);
                let mut right_groups = rhs.groups(&right_ids, right_keys.as_ref(), excluded)?;
                let matched = left_groups
                    .into_iter()
                    .filter_map(|(key, rows)| right_groups.remove(&key).map(|peers| (rows, peers)));
                for (left_rows, mut right_rows) in matched {
                    right_rows.sort_unstable();
                    projection.extend(nearest_pairs(&left_rows, &right_rows, bound));
                }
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
