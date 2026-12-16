//! Read a projected relation directly from the current file's native syntax data.
use super::interface::NativeTablesServicePort;
use super::schema::NativeWidth;
use super::schema::{BucketBudget, BucketMaterialize, BucketScan, BucketedTable, NativeProjection};
use crate::compare::types::LiteralWord;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::file_resources::types::OpenFileBytes;
use crate::operator_catalog::concepts::select_execution::schema::ColumnPredicate;
use crate::operator_catalog::concepts::select_execution::schema::Fallibility;
use crate::operator_catalog::errors::OperatorFault;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::TreeForm;
use crate::run::concepts::native_rows::interface::NativeRowsServicePort;
use crate::run::concepts::writer_store::interface::WriterStoreServicePort as _;
use crate::run::types::{FieldWords, FileBuffers, NativeExtent, TextCarriage};
use instrumentation::Instruments;
use ryo_symbols::lookup::types::{TextBytes, TextLookup};
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{ByteSpan, CellWord, Count, Offset, Position};
use ryo_table::table_fill::interface::TableFillServicePort;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort as _;
use ryo_tree::tree_read::types::{Element, FieldCode, FileSummary, KindBits, TokenText};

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
    source: OpenFileBytes<'_>,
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
    let Some(line_idx) = line.checked_sub(1) else {
        return Err(OperatorFault::InvalidSpan);
    };
    let Some(&start) = starts.get(line_idx) else {
        return Err(OperatorFault::InvalidSpan);
    };
    Ok(SourcePlace {
        line: line.into(),
        column: (offset - usize::from(start)).into(),
    })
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
pub(super) struct NativeTablesService<I> {
    /// Observer shared with the execution that opened this service.
    instruments: I,
}
impl<I: Instruments> NativeTablesService<I> {
    /// Report projection results to the current execution.
    pub(super) fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> NativeTablesServicePort for NativeTablesService<I> {
    type Kit = I;
    fn observer(&self) -> &I {
        &self.instruments
    }
    type Rows<'a, S, P, R>
        = NativeRowsService<'a, Self, S, P, R>
    where
        Self: 'a,
        S: Tables + 'a,
        P: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
}

/// Retain one coherent set of tree, file and store borrows while reading native rows.
pub(super) struct NativeRowsService<'a, W: NativeTablesServicePort, S: Tables, P, R> {
    /// Borrow the worker selected for the whole evaluation.
    instruments: &'a W::Kit,
    /// Store and reusable worker scratch.
    buffers: &'a mut FileBuffers<S>,
    /// Tree and bound native columns.
    inputs: &'a P,
    /// File bytes and dictionary.
    resources: &'a mut R,
}

impl<'a, I: Instruments, W: NativeTablesServicePort<Kit = I>, S: Tables, P, R>
    NativeRowsService<'a, W, S, P, R>
{
    /// Keep the worker's original observer and file state for a single read.
    pub(super) const fn new(
        instruments: &'a I,
        buffers: &'a mut FileBuffers<S>,
        inputs: &'a P,
        resources: &'a mut R,
    ) -> Self {
        Self {
            instruments,
            buffers,
            inputs,
            resources,
        }
    }
}
impl<'a, W: NativeTablesServicePort, S: Tables, P, R>
    From<(&'a W, &'a mut FileBuffers<S>, &'a P, &'a mut R)> for NativeRowsService<'a, W, S, P, R>
{
    fn from(
        (worker, buffers, inputs, resources): (&'a W, &'a mut FileBuffers<S>, &'a P, &'a mut R),
    ) -> Self {
        Self::new(worker.observer(), buffers, inputs, resources)
    }
}
impl<I, S, P, R> NativeRowsServicePort for NativeRowsService<'_, NativeTablesService<I>, S, P, R>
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
        let Some(slices) = self.bucket_slices(projection.form, extent, &required)? else {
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
impl<'a, W: NativeTablesServicePort, S, P, R> NativeRowsService<'a, W, S, P, R>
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
        form: TreeForm,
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
        match form {
            TreeForm::Elements => {
                let kind_words = inputs.kind_words();
                if inputs
                    .tree_reader()
                    .kinds(tree)
                    .any(|code| usize::from(u16::from(code)) >= kind_words.len())
                {
                    return Err(OperatorFault::Unbound);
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
                    FieldWords::Fixed(words) | FieldWords::File(words) => words,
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
        mut self,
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
        let mut out = self.buffers.store.temporary_writer(
            &mut self.buffers.scratch,
            writer,
            shape,
            positions.len().into(),
        )?;
        let mut fields = std::iter::repeat_with(|| TableFillServicePort::take(&mut out))
            .take(width)
            .collect::<Vec<_>>();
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
                let word = self.native_word(form, at, physical, file)?;
                field.push(word);
            }
            Ok(())
        });
        for mut field in fields {
            if written.is_err() {
                field.clear();
            }
            TableFillServicePort::column(&mut out, field);
        }
        let table = out.finish();
        if let Err(fault) = written {
            self.buffers.store.release(table);
            return Err(fault);
        }
        self.buffers.scratch.temporaries.push(table.clone());
        Ok(table)
    }

    /// Decode one requested physical column at a validated tree position.
    fn native_word(
        &mut self,
        form: TreeForm,
        at: Position,
        physical: ColumnNumber,
        file: CellWord,
    ) -> Result<CellWord, OperatorFault> {
        let inputs = self.inputs;
        let resources = &mut *self.resources;
        let buffers = &mut self.buffers.scratch;
        let symbol = |dictionary: &mut R, bytes: TextBytes<'_>| {
            CellWord::from(u64::from(u32::from(dictionary.intern_word(bytes))))
        };
        let tree = inputs.tree();
        let span = || Element::from((tree, at)).span;
        let physical = u32::from(physical);
        Ok(match (form, physical) {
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
                if inputs.text_kinds().get(kind) == Some(&TextCarriage::Carries) {
                    match inputs.tree_reader().decoded_of(tree, at) {
                        TokenText::Decoded(text) => {
                            symbol(resources, <&str>::from(text).as_bytes().into())
                        }
                        TokenText::AsWritten => {
                            let range = span();
                            let Some(bytes) = <&[u8]>::from(resources.source()).get(
                                usize::try_from(u32::from(range.start))
                                    .map_err(|_overflow| OperatorFault::InvalidSpan)?
                                    ..usize::try_from(u32::from(range.end))
                                        .map_err(|_overflow| OperatorFault::InvalidSpan)?,
                            ) else {
                                return Err(OperatorFault::InvalidSpan);
                            };
                            buffers.spelling.0.clear();
                            buffers.spelling.0.extend_from_slice(bytes);
                            symbol(resources, buffers.spelling.0.as_slice().into())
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
            (TreeForm::Edges, 0) => u64::from(u32::from(Element::from((tree, at)).parent)).into(),
            (TreeForm::Edges, 2) => u64::from(u32::from(Element::from((tree, at)).ordinal)).into(),
            (TreeForm::Edges, 3) => {
                let fields = match inputs.field_words() {
                    FieldWords::Fixed(words) | FieldWords::File(words) => words,
                };
                fields
                    .get(usize::from(u16::from(Element::from((tree, at)).field)))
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
                let place = location(&mut buffers.lines, resources.source(), offset)?;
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
}
