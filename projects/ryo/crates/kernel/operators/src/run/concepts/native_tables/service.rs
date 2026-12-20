//! Read a projected relation directly from the current file's native syntax data.
use super::interface::NativeTablesServicePort;
use super::schema::NativeWidth;
use super::schema::{BucketBudget, BucketMaterialize, BucketScan, BucketedTable, NativeProjection};
use crate::compare::types::LiteralWord;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::file_resources::types::OpenFileBytes;
use crate::frame_owner::types::FrameLoan;
use crate::operator_catalog::concepts::select_execution::schema::ColumnPredicate;
use crate::operator_catalog::concepts::select_execution::schema::Fallibility;
use crate::operator_catalog::errors::OperatorFault;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::TreeForm;
use crate::run::concepts::native_rows::interface::NativeRowsServicePort;
use crate::run::concepts::writers::interface::{WriterSessionServicePort as _, WritersServicePort};
use crate::run::types::FileBuffers;
use crate::run::types::{NativeExtent, TextCarriage, TraversalFieldWords};
use instrumentation::Instruments;
use ryo_symbols::lookup::types::{TextBytes, TextLookup};
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{ByteSpan, CellWord, Count, Offset, Position};
use ryo_table::table_fill::interface::TableFillServicePort;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort as _;
use ryo_tree::tree_read::types::{
    Element, FieldCode, FileSummary, KindBits, Presence, SpanValidity, TokenText,
};

/// Tree values that still need the open file or its dictionary are resolved during the write.
enum NativeValue<'a> {
    /// A column already encoded for the table.
    Word(CellWord),
    /// A spelling borrowed from the tree or the empty fallback.
    Text(TextBytes<'a>),
    /// An undecoded token borrowed by byte range.
    Spelling(ByteSpan),
    /// One-based physical line.
    Line(Offset),
    /// Zero-based byte displacement within a line.
    Column(Offset),
}

/// CR, LF and CRLF each introduce one physical line.
fn line_starts(source: OpenFileBytes<'_>) -> impl Iterator<Item = Count> + '_ {
    let bytes = <&[u8]>::from(source);
    std::iter::once(Count::from(0_usize)).chain(bytes.iter().enumerate().filter_map(
        |(index, byte)| {
            (*byte == b'\n' || *byte == b'\r' && bytes.get(index + 1) != Some(&b'\n'))
                .then_some((index + 1).into())
        },
    ))
}

/// Validate both token boundaries before borrowing a raw spelling.
fn spelling(source: OpenFileBytes<'_>, range: ByteSpan) -> Result<TextBytes<'_>, OperatorFault> {
    let start =
        usize::try_from(u32::from(range.start)).map_err(|_overflow| OperatorFault::InvalidSpan)?;
    let end =
        usize::try_from(u32::from(range.end)).map_err(|_overflow| OperatorFault::InvalidSpan)?;
    <&[u8]>::from(source)
        .get(start..end)
        .map(TextBytes::from)
        .ok_or(OperatorFault::InvalidSpan)
}

/// Slice sorted tree positions to the visible file extent.
fn cut_positions(slice: &[Position], extent: NativeExtent, limit: Position) -> &[Position] {
    match extent {
        NativeExtent::Whole => slice,
        NativeExtent::Own => {
            let end = slice.partition_point(|pos| *pos < limit);
            slice.get(..end).unwrap_or(slice)
        }
        NativeExtent::Filled => &[],
    }
}

/// Read and measure the worker’s native relation projections.
#[derive(Clone)]
pub(super) struct NativeTablesService<I, Y, Buffers = (), Inputs = (), Resources = ()> {
    /// Observer shared with the execution that opened this service.
    instruments: I,
    /// Policy for prepared outputs on this worker.
    writers: Y,
    /// Exclusive store and file state for an active projection.
    buffers: Buffers,
    /// Bound tree and native input columns.
    inputs: Inputs,
    /// The file dictionary and contents.
    resources: Resources,
}
impl<I, Y> AsRef<Y> for NativeTablesService<I, Y> {
    fn as_ref(&self) -> &Y {
        &self.writers
    }
}
impl<I: Instruments, Y: WritersServicePort> NativeTablesService<I, Y> {
    /// Report projection results to the current execution.
    pub(super) fn new(instruments: I, writers: Y) -> Self {
        Self {
            instruments,
            writers,
            buffers: (),
            inputs: (),
            resources: (),
        }
    }
}
impl<I: Instruments, Y: WritersServicePort> NativeTablesServicePort for NativeTablesService<I, Y> {
    type Kit = I;
    fn observer(&self) -> &I {
        &self.instruments
    }
    type Rows<'a, S, P, R>
        = NativeTablesService<&'a I, &'a Y, FrameLoan<&'a mut FileBuffers<S>>, &'a P, &'a mut R>
    where
        Self: 'a,
        S: Tables + 'a,
        P: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
}

impl<'a, Y: WritersServicePort, W: NativeTablesServicePort + AsRef<Y>, S: Tables, P, R>
    From<(&'a W, FrameLoan<&'a mut FileBuffers<S>>, &'a P, &'a mut R)>
    for NativeTablesService<&'a W::Kit, &'a Y, FrameLoan<&'a mut FileBuffers<S>>, &'a P, &'a mut R>
{
    fn from(
        (worker, buffers, inputs, resources): (
            &'a W,
            FrameLoan<&'a mut FileBuffers<S>>,
            &'a P,
            &'a mut R,
        ),
    ) -> Self {
        Self {
            instruments: worker.observer(),
            writers: worker.as_ref(),
            buffers,
            inputs,
            resources,
        }
    }
}
impl<'a, I, Y: WritersServicePort, S, P, R> NativeRowsServicePort
    for NativeTablesService<&'a I, &'a Y, FrameLoan<&'a mut FileBuffers<S>>, &'a P, &'a mut R>
where
    I: Instruments,
    S: Tables,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    type Table = S::Table;
    fn materialize(
        self,
        projection: NativeProjection<'_>,
        extent: NativeExtent,
        file: CellWord,
    ) -> Result<Self::Table, OperatorFault> {
        self.instruments.measure_result(
            concat!(module_path!(), stringify!(::materialize)).into(),
            || {
                let limit = usize::from(self.visible_limit(extent)?);
                self.write(
                    projection,
                    file,
                    (0..limit).map(|id| {
                        u32::try_from(id)
                            .map(Position::from)
                            .map_err(|_overflow| OperatorFault::ShapeMismatch)
                    }),
                )
            },
        )
    }

    fn materialize_bucket(
        self,
        scan: BucketScan<'_>,
    ) -> Result<BucketMaterialize<Self::Table>, OperatorFault> {
        let BucketScan {
            projection,
            extent,
            file,
            source_ordinal,
            condition,
            max_bucket_rows,
        } = scan;
        if Fallibility::from(condition) == Fallibility::Fallible {
            return Ok(BucketMaterialize::Declined);
        }
        let target_physical: ColumnNumber = match projection.form {
            TreeForm::Elements => 1_u32.into(),
            TreeForm::Edges => 3_u32.into(),
            TreeForm::Places | TreeForm::TokenLinks => return Ok(BucketMaterialize::Declined),
        };
        let width = projection.shape.as_ref().len();
        let logical_column = if projection.columns.is_empty() {
            let idx = usize::try_from(u32::from(target_physical)).unwrap_or(usize::MAX);
            (idx < width).then_some(target_physical)
        } else if let Some(pos) = projection
            .columns
            .iter()
            .position(|&col| col == target_physical)
            && let Ok(col) = u32::try_from(pos)
        {
            Some(ColumnNumber::from(col))
        } else {
            None
        };
        let Some(logical_column) = logical_column else {
            return Ok(BucketMaterialize::Declined);
        };
        let Some(required) =
            Option::<Vec<_>>::from(ColumnPredicate(condition, source_ordinal, logical_column))
        else {
            return Ok(BucketMaterialize::Declined);
        };
        let Some(slices) = self.bucket_slices(projection, extent, &required)? else {
            return Ok(BucketMaterialize::Declined);
        };
        if let BucketBudget::Below(budget) = max_bucket_rows {
            let total: usize = slices.iter().map(|slice| slice.len()).sum();
            if total >= usize::from(budget) {
                return Ok(BucketMaterialize::Declined);
            }
        }
        let table = match slices.as_slice() {
            [] => {
                let _width = NativeWidth::try_from(projection)?;
                return Ok(BucketMaterialize::Empty);
            }
            [only] => self.write(projection, file, only.iter().copied().map(Ok))?,
            many => {
                let total: usize = many.iter().map(|slice| slice.len()).sum();
                let mut merged = Vec::with_capacity(total);
                for slice in many {
                    merged.extend_from_slice(slice);
                }
                merged.sort_unstable();
                merged.dedup();
                self.write(projection, file, merged.into_iter().map(Ok))?
            }
        };
        Ok(BucketMaterialize::Matched(BucketedTable {
            table,
            column: logical_column,
        }))
    }

    fn project(
        self,
        projection: NativeProjection<'_>,
        extent: NativeExtent,
        file: CellWord,
        positions: &[Position],
    ) -> Result<Self::Table, OperatorFault> {
        let limit = usize::from(self.visible_limit(extent)?);
        self.write(
            projection,
            file,
            positions.iter().copied().map(|at| {
                if usize::try_from(u32::from(at)).is_ok_and(|idx| idx < limit) {
                    Ok(at)
                } else {
                    Err(OperatorFault::ShapeMismatch)
                }
            }),
        )
    }
}
impl<'a, I: Instruments, Y: WritersServicePort, S, P, R>
    NativeTablesService<&'a I, &'a Y, FrameLoan<&'a mut FileBuffers<S>>, &'a P, &'a mut R>
where
    S: Tables,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    /// The same exclusive bound applies to sequential and indexed reads.
    fn visible_limit(&self, extent: NativeExtent) -> Result<Count, OperatorFault> {
        let summary = FileSummary::from(self.inputs.tree());
        match extent {
            NativeExtent::Own => usize::try_from(u32::from(summary.own_end))
                .map(Count::from)
                .map_err(|_overflow| OperatorFault::ShapeMismatch),
            NativeExtent::Whole => Ok(summary.elements),
            NativeExtent::Filled => Err(OperatorFault::WrongOperation),
        }
    }

    /// Collect matching slices directly from the original tree.
    fn bucket_slices(
        &self,
        projection: NativeProjection<'_>,
        extent: NativeExtent,
        required: &[LiteralWord],
    ) -> Result<Option<Vec<&'a [Position]>>, OperatorFault> {
        let inputs = self.inputs;
        let resources = &*self.resources;
        let tree = inputs.tree();
        let limit = match extent {
            NativeExtent::Own => FileSummary::from(tree).own_end,
            NativeExtent::Whole => Position::from(
                u32::try_from(usize::from(FileSummary::from(tree).elements))
                    .map_err(|_overflow| OperatorFault::ShapeMismatch)?,
            ),
            NativeExtent::Filled => return Ok(None),
        };
        let mut slices = Vec::new();
        match projection.form {
            TreeForm::Elements => {
                let kind_words = inputs.kind_words();
                let bytes = Count::from(<&[u8]>::from(resources.source()).len());
                let own = if matches!(extent, NativeExtent::Own) {
                    Presence::Present
                } else {
                    Presence::Absent
                };
                let reads_text =
                    projection.columns.is_empty() || projection.columns.contains(&2_u32.into());
                let check_text = reads_text
                    && SpanValidity::from((tree, bytes, own)).invalid_text == Presence::Present;
                for code in inputs.tree_reader().kinds(tree) {
                    let index = usize::from(u16::from(code));
                    if index >= kind_words.len() {
                        return Err(OperatorFault::Unbound);
                    }
                    if check_text
                        && inputs.text_kinds().get(index) == Some(&TextCarriage::Carries)
                        && SpanValidity::from((tree, code, bytes, own)).invalid_text
                            == Presence::Present
                    {
                        return Ok(None);
                    }
                }
                for (code, word) in kind_words.iter().enumerate() {
                    let target = LiteralWord(u64::from(*word));
                    if required.binary_search(&target).is_ok()
                        && let Ok(code) = u16::try_from(code)
                    {
                        let slice = cut_positions(&tree[KindBits::from(code)], extent, limit);
                        if !slice.is_empty() {
                            slices.push(slice);
                        }
                    }
                }
            }
            TreeForm::Edges => {
                if let TextLookup::Found(empty_id) = resources.find_word([].as_slice().into()) {
                    let empty_word = LiteralWord(u64::from(u32::from(empty_id)));
                    if required.binary_search(&empty_word).is_ok() {
                        return Ok(None);
                    }
                }
                let field_words = match inputs.field_words() {
                    TraversalFieldWords::Fixed(words) | TraversalFieldWords::File(words) => words,
                };
                for (code, word) in field_words.iter().enumerate() {
                    let target = LiteralWord(u64::from(*word));
                    if required.binary_search(&target).is_ok()
                        && let Ok(code) = u16::try_from(code)
                    {
                        let slice = cut_positions(&tree[FieldCode::from(code)], extent, limit);
                        if !slice.is_empty() {
                            slices.push(slice);
                        }
                    }
                }
            }
            TreeForm::Places | TreeForm::TokenLinks => return Ok(None),
        }
        Ok(Some(slices))
    }

    /// Write projected rows in the order selected by the full reader or index.
    fn write(
        self,
        projection: NativeProjection<'_>,
        file: CellWord,
        positions: impl ExactSizeIterator<Item = Result<Position, OperatorFault>>,
    ) -> Result<S::Table, OperatorFault> {
        let NativeProjection {
            writer,
            shape,
            form,
            columns,
        } = projection;
        let NativeWidth(width) = NativeWidth::try_from(projection)?;
        let tree = self.inputs.tree();
        let mut out = Y::Session::from((self.writers, FrameLoan(&mut *self.buffers.0)))
            .temporary_writer(writer, shape, positions.len().into())?;
        let mut fields = std::iter::repeat_with(|| TableFillServicePort::take(&mut out))
            .take(width)
            .collect::<Vec<_>>();
        // Only a requested bad endpoint faults. An invalid kind elsewhere in
        // the tree merely enables the bounds check for this projection.
        let place_limit = if form == TreeForm::Places {
            let bytes = <&[u8]>::from(self.resources.source()).len();
            (SpanValidity::from((tree, bytes.into(), Presence::Absent)).invalid_places
                == Presence::Present)
                .then_some(bytes)
        } else {
            None
        };
        let written = positions.into_iter().try_for_each(|number| {
            let at = number?;
            if form == TreeForm::Edges
                && (u32::from(at) == 0 || Element::from((tree, at)).parent == at)
            {
                return Ok(());
            }
            // Implied nodes and decoded properties belong to the tree but have no location.
            // Exclude them even when the projection never reads a coordinate.
            if form == TreeForm::Places && Element::from((tree, at)).span == ByteSpan::NO_SPAN {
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
                let value = self.native_value(form, at, physical, file)?;
                let word = match value {
                    NativeValue::Word(word) => word,
                    NativeValue::Text(text) => {
                        u64::from(u32::from(self.resources.intern_word(text))).into()
                    }
                    NativeValue::Spelling(range) => {
                        let bytes = spelling(self.resources.source(), range)?;
                        let spelling = &mut self.buffers.0.scratch.spelling.0;
                        spelling.clear();
                        spelling.extend_from_slice(<&[u8]>::from(bytes));
                        u64::from(u32::from(
                            self.resources.intern_word(spelling.as_slice().into()),
                        ))
                        .into()
                    }
                    NativeValue::Line(offset) | NativeValue::Column(offset) => {
                        let source = self.resources.source();
                        let offset = usize::try_from(u32::from(offset))
                            .map_err(|_overflow| OperatorFault::InvalidSpan)?;
                        if place_limit.is_some_and(|limit| offset > limit) {
                            return Err(OperatorFault::InvalidSpan);
                        }
                        let starts = &mut self.buffers.0.scratch.lines;
                        if starts.is_empty() {
                            starts.extend(line_starts(source));
                        }
                        let line = starts.partition_point(|start| usize::from(*start) <= offset);
                        let coordinate = if matches!(value, NativeValue::Line(_)) {
                            line
                        } else {
                            let start = line
                                .checked_sub(1)
                                .and_then(|idx| starts.get(idx))
                                .ok_or(OperatorFault::InvalidSpan)?;
                            offset - usize::from(*start)
                        };
                        u64::try_from(coordinate)
                            .map_err(|_cause| OperatorFault::InvalidSpan)?
                            .into()
                    }
                };
                field.0.push(word);
            }
            Ok(())
        });
        for mut field in fields {
            if written.is_err() {
                field.0.clear();
            }
            TableFillServicePort::column(&mut out, field);
        }
        let table = out.finish();
        if let Err(fault) = written {
            self.buffers.0.store.release(table);
            return Err(fault);
        }
        self.buffers.0.scratch.temporaries.push(table.clone());
        Ok(table)
    }

    /// Decode one requested physical column at a validated tree position.
    fn native_value(
        &self,
        form: TreeForm,
        at: Position,
        physical: ColumnNumber,
        file: CellWord,
    ) -> Result<NativeValue<'a>, OperatorFault> {
        let inputs = self.inputs;
        let tree = inputs.tree();
        let span = || Element::from((tree, at)).span;
        let physical = u32::from(physical);
        Ok(NativeValue::Word(match (form, physical) {
            (TreeForm::Elements | TreeForm::Places, 0) | (TreeForm::Edges, 1) => {
                u64::from(u32::from(at)).into()
            }
            (TreeForm::Elements, 1) => {
                let Some(&word) = inputs
                    .kind_words()
                    .get(usize::from(u16::from(Element::from((tree, at)).kind)))
                else {
                    return Err(OperatorFault::Unbound);
                };
                word
            }
            (TreeForm::Elements, 2) => {
                let kind = usize::from(u16::from(Element::from((tree, at)).kind));
                if inputs.text_kinds().get(kind) != Some(&TextCarriage::Carries) {
                    return Ok(NativeValue::Text([].as_slice().into()));
                }
                return Ok(match inputs.tree_reader().decoded_of(tree, at) {
                    TokenText::Decoded(text) => {
                        NativeValue::Text(<&str>::from(text).as_bytes().into())
                    }
                    TokenText::AsWritten => NativeValue::Spelling(span()),
                });
            }
            (TreeForm::Elements, 3) | (TreeForm::Edges, 4) | (TreeForm::Places, 1) => file,
            (TreeForm::Elements, 4) | (TreeForm::Places, 2) => {
                let range = span();
                ((u64::from(u32::from(range.start)) << u32::BITS) | u64::from(u32::from(range.end)))
                    .into()
            }
            (TreeForm::Edges, 0) => u64::from(u32::from(Element::from((tree, at)).parent)).into(),
            (TreeForm::Edges, 2) => u64::from(u32::from(Element::from((tree, at)).ordinal)).into(),
            (TreeForm::Edges, 3) => {
                let fields = match inputs.field_words() {
                    TraversalFieldWords::Fixed(words) | TraversalFieldWords::File(words) => words,
                };
                let Some(&word) =
                    fields.get(usize::from(u16::from(Element::from((tree, at)).field)))
                else {
                    return Ok(NativeValue::Text([].as_slice().into()));
                };
                word
            }
            (TreeForm::Places, 3) => return Ok(NativeValue::Line(span().start)),
            (TreeForm::Places, 4) => return Ok(NativeValue::Line(span().end)),
            (TreeForm::Places, 7) => return Ok(NativeValue::Column(span().start)),
            (TreeForm::Places, 8) => return Ok(NativeValue::Column(span().end)),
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
        }))
    }
}
