//! Read a projected relation directly from the current file's native syntax data.
use super::interface::NativeTablesServicePort;
use super::schema::NativeWidth;
use super::schema::{
    BucketBudget, BucketMaterialize, BucketScan, BucketedTable, NativeProjection, RowSelection,
};
use crate::compare::types::LiteralWord;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::file_resources::types::OpenFileBytes;
use crate::frame_owner::types::FrameLoan;
use crate::operator_catalog::collections::operators::select::types::Fallibility;
use crate::operator_catalog::concepts::select_execution::schema::ColumnPredicate;
use crate::operator_catalog::errors::OperatorFault;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::TreeForm;
use crate::run::concepts::native_rows::interface::NativeRowsServicePort;
use crate::run::concepts::writers::interface::{WriterSessionServicePort as _, WritersServicePort};
use crate::run::types::FileBuffers;
use crate::run::types::{
    ColumnMask, ElementWordSlot, FileTextEpoch, NativeExtent, TextCarriage, TraversalFieldWords,
    TreeKindsValidity, TreeSpanValidity,
};
use instrumentation::Instruments;
use ryo_symbols::lookup::types::{TextBytes, TextLookup};
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{ByteSpan, CellWord, Count, Offset, Position};
use ryo_table::table_fill::interface::TableFillServicePort;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort as _;
use ryo_tree::tree_read::types::{
    Element, ElementSlices, FieldCode, FileSummary, KindBits, TokenText,
};

/// Borrow the span of `at` from contiguous tree span slices.
#[inline]
fn span_at(spans: &[ByteSpan], at: Position) -> ByteSpan {
    let idx = usize::try_from(u32::from(at)).unwrap_or(usize::MAX);
    spans.get(idx).copied().unwrap_or(ByteSpan {
        start: Offset::from(0),
        end: Offset::from(0),
    })
}

/// Encode a byte span into its packed 64-bit table cell representation.
#[inline]
fn pack_span(span: ByteSpan) -> CellWord {
    ((u64::from(u32::from(span.start)) << u32::BITS) | u64::from(u32::from(span.end))).into()
}

/// Filter contiguous positions `0..limit` for forms that exclude roots or implied nodes.
fn filter_contiguous_positions(
    form: TreeForm,
    limit: usize,
    slices: ElementSlices<'_>,
) -> Result<Option<Vec<Position>>, OperatorFault> {
    if limit > 0 {
        let _last = u32::try_from(limit - 1).map_err(|_overflow| OperatorFault::ShapeMismatch)?;
    }
    match form {
        TreeForm::Elements => Ok(None),
        TreeForm::Edges => {
            let mut kept = Vec::with_capacity(limit.saturating_sub(1));
            for idx in 1..limit {
                let pos = Position::from(
                    u32::try_from(idx).map_err(|_overflow| OperatorFault::ShapeMismatch)?,
                );
                if slices.parents.get(idx).copied().unwrap_or(pos) != pos {
                    kept.push(pos);
                }
            }
            Ok(Some(kept))
        }
        TreeForm::Places => {
            let mut kept = Vec::with_capacity(limit);
            let zero = ByteSpan {
                start: Offset::from(0),
                end: Offset::from(0),
            };
            for idx in 0..limit {
                if slices.spans.get(idx).copied().unwrap_or(zero) != ByteSpan::NO_SPAN {
                    kept.push(Position::from(
                        u32::try_from(idx).map_err(|_overflow| OperatorFault::ShapeMismatch)?,
                    ));
                }
            }
            Ok(Some(kept))
        }
        TreeForm::TokenLinks => Err(OperatorFault::WrongOperation),
    }
}

/// Filter explicit validated positions for forms that exclude roots or implied nodes.
fn filter_slice_positions(
    form: TreeForm,
    positions: &[Position],
    slices: ElementSlices<'_>,
) -> Result<Option<Vec<Position>>, OperatorFault> {
    match form {
        TreeForm::Elements => Ok(None),
        TreeForm::Edges => {
            let mut kept = Vec::with_capacity(positions.len());
            for &at in positions {
                let raw = u32::from(at);
                let idx = usize::try_from(raw).unwrap_or(usize::MAX);
                if raw != 0 && slices.parents.get(idx).copied().unwrap_or(at) != at {
                    kept.push(at);
                }
            }
            Ok(Some(kept))
        }
        TreeForm::Places => {
            let mut kept = Vec::with_capacity(positions.len());
            for &at in positions {
                if span_at(slices.spans, at) != ByteSpan::NO_SPAN {
                    kept.push(at);
                }
            }
            Ok(Some(kept))
        }
        TreeForm::TokenLinks => Err(OperatorFault::WrongOperation),
    }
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

/// Whether `projection` exposes physical column `physical`.
fn projection_projects(projection: NativeProjection<'_>, physical: ColumnNumber) -> bool {
    let width = projection.shape.as_ref().len();
    if projection.columns.is_empty() {
        usize::try_from(u32::from(physical)).is_ok_and(|index| index < width)
    } else {
        projection.columns.contains(&physical)
    }
}

/// Validate once per file that all present grammar kinds fit within `kind_words`.
fn validate_tree_kinds_cached<S, P>(
    buffers: &mut FileBuffers<S>,
    inputs: &P,
) -> Result<(), OperatorFault>
where
    S: Tables,
    P: PlanInputsServicePort<S>,
{
    let kind_len = inputs.kind_words().len();
    let max_kind = match buffers.scratch.tree_kinds_valid {
        TreeKindsValidity::Empty => return Ok(()),
        TreeKindsValidity::MaxKind(max) => max,
        TreeKindsValidity::Unchecked => {
            let mut highest: Option<u16> = None;
            for code in inputs.tree_reader().kinds(inputs.tree()) {
                let raw = u16::from(code);
                highest = Some(highest.map_or(raw, |prev| prev.max(raw)));
            }
            match highest {
                None => {
                    buffers.scratch.tree_kinds_valid = TreeKindsValidity::Empty;
                    return Ok(());
                }
                Some(max) => {
                    buffers.scratch.tree_kinds_valid = TreeKindsValidity::MaxKind(max);
                    max
                }
            }
        }
    };
    if usize::from(max_kind) >= kind_len {
        Err(OperatorFault::Unbound)
    } else {
        Ok(())
    }
}

/// Validate once per file extent that all `AsWritten` text-carrying token spans lie within `source`.
fn validate_tree_spans_cached<S, P, R>(
    buffers: &mut FileBuffers<S>,
    inputs: &P,
    resources: &R,
    extent: NativeExtent,
) -> Result<(), OperatorFault>
where
    S: Tables,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    let slot = match extent {
        NativeExtent::Own => 0_usize,
        NativeExtent::Whole => 1_usize,
        NativeExtent::Filled => return Ok(()),
    };
    match buffers
        .scratch
        .tree_spans_valid
        .get(slot)
        .copied()
        .unwrap_or_default()
    {
        TreeSpanValidity::Valid => return Ok(()),
        TreeSpanValidity::Invalid => return Err(OperatorFault::InvalidSpan),
        TreeSpanValidity::Unchecked => {}
    }
    let tree = inputs.tree();
    let limit = match extent {
        NativeExtent::Own => FileSummary::from(tree).own_end,
        NativeExtent::Whole => Position::from(
            u32::try_from(usize::from(FileSummary::from(tree).elements))
                .map_err(|_overflow| OperatorFault::ShapeMismatch)?,
        ),
        NativeExtent::Filled => return Ok(()),
    };
    let source_len = <&[u8]>::from(resources.source()).len();
    let text_kinds = inputs.text_kinds();
    let reader = inputs.tree_reader();
    for kind in reader.kinds(tree) {
        if text_kinds.get(usize::from(u16::from(kind))) != Some(&TextCarriage::Carries) {
            continue;
        }
        for &pos in cut_positions(&tree[kind], extent, limit) {
            if matches!(reader.decoded_of(tree, pos), TokenText::AsWritten) {
                let range = Element::from((tree, pos)).span;
                let start = usize::try_from(u32::from(range.start)).unwrap_or(usize::MAX);
                let end = usize::try_from(u32::from(range.end)).unwrap_or(usize::MAX);
                if start > end || end > source_len {
                    if let Some(entry) = buffers.scratch.tree_spans_valid.get_mut(slot) {
                        *entry = TreeSpanValidity::Invalid;
                    }
                    return Err(OperatorFault::InvalidSpan);
                }
            }
        }
    }
    if let Some(entry) = buffers.scratch.tree_spans_valid.get_mut(slot) {
        *entry = TreeSpanValidity::Valid;
    }
    Ok(())
}

/// Validate once per file extent that all non-absent `Places` spans lie within `source`.
fn validate_places_spans_cached<S, P, R>(
    buffers: &mut FileBuffers<S>,
    inputs: &P,
    resources: &R,
    extent: NativeExtent,
) -> Result<(), OperatorFault>
where
    S: Tables,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    let slot = match extent {
        NativeExtent::Own => 0_usize,
        NativeExtent::Whole => 1_usize,
        NativeExtent::Filled => return Ok(()),
    };
    match buffers
        .scratch
        .places_spans_valid
        .get(slot)
        .copied()
        .unwrap_or_default()
    {
        TreeSpanValidity::Valid => return Ok(()),
        TreeSpanValidity::Invalid => return Err(OperatorFault::InvalidSpan),
        TreeSpanValidity::Unchecked => {}
    }
    let tree = inputs.tree();
    let limit = match extent {
        NativeExtent::Own => usize::try_from(u32::from(FileSummary::from(tree).own_end))
            .map_err(|_overflow| OperatorFault::ShapeMismatch)?,
        NativeExtent::Whole => usize::from(FileSummary::from(tree).elements),
        NativeExtent::Filled => return Ok(()),
    };
    let source_len = <&[u8]>::from(resources.source()).len();
    let slices = ElementSlices::from(tree);
    let end_limit = limit.min(slices.spans.len());
    for &range in slices.spans.get(..end_limit).unwrap_or_default() {
        if range == ByteSpan::NO_SPAN {
            continue;
        }
        let start = usize::try_from(u32::from(range.start)).unwrap_or(usize::MAX);
        let end = usize::try_from(u32::from(range.end)).unwrap_or(usize::MAX);
        if start > source_len || end > source_len {
            if let Some(entry) = buffers.scratch.places_spans_valid.get_mut(slot) {
                *entry = TreeSpanValidity::Invalid;
            }
            return Err(OperatorFault::InvalidSpan);
        }
    }
    if let Some(entry) = buffers.scratch.places_spans_valid.get_mut(slot) {
        *entry = TreeSpanValidity::Valid;
    }
    Ok(())
}

/// Whether a `Places` projection exposes any line or column coordinate column (`3 | 4 | 7 | 8`).
fn projects_places_coord(projection: NativeProjection<'_>) -> bool {
    projection_projects(projection, 3.into())
        || projection_projects(projection, 4.into())
        || projection_projects(projection, 7.into())
        || projection_projects(projection, 8.into())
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
                let slices = ElementSlices::from(self.inputs.tree());
                let filtered = filter_contiguous_positions(projection.form, limit, slices)?;
                let rows = match filtered.as_deref() {
                    Some(positions) => RowSelection::Positions(positions),
                    None => RowSelection::Contiguous(limit),
                };
                self.write_selected(projection, Some(extent), file, rows)
            },
        )
    }

    fn materialize_bucket(
        mut self,
        scan: BucketScan<'_>,
    ) -> Result<BucketMaterialize<Self::Table>, OperatorFault> {
        let BucketScan {
            projection,
            extent,
            file,
            source_ordinal,
            condition,
            precomputed_required,
            max_bucket_rows,
        } = scan;
        if precomputed_required.is_none() && Fallibility::from(condition) == Fallibility::Fallible {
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
        let owned_required;
        let required: &[LiteralWord] = if let Some(pre) = precomputed_required {
            pre
        } else {
            let Some(found) =
                Option::<Vec<_>>::from(ColumnPredicate(condition, source_ordinal, logical_column))
            else {
                return Ok(BucketMaterialize::Declined);
            };
            owned_required = found;
            owned_required.as_slice()
        };
        let Some(slices) = self.bucket_slices(projection.form, extent, required)? else {
            return Ok(BucketMaterialize::Declined);
        };
        if let BucketBudget::Below(budget) = max_bucket_rows {
            let total: usize = slices.iter().map(|slice| slice.len()).sum();
            if total >= usize::from(budget) {
                return Ok(BucketMaterialize::Declined);
            }
        }
        if slices.is_empty() {
            let _width = NativeWidth::try_from(projection)?;
            return Ok(BucketMaterialize::Empty);
        }
        if projection.form == TreeForm::Elements
            && projection.used_columns != ColumnMask::ALL
            && projection_projects(projection, 1.into())
        {
            self.validate_tree_kinds()?;
        }
        let slices_view = ElementSlices::from(self.inputs.tree());
        let table = match slices.as_slice() {
            [] => return Ok(BucketMaterialize::Empty),
            [only] => {
                let filtered = filter_slice_positions(projection.form, only, slices_view)?;
                let rows = RowSelection::Positions(filtered.as_deref().unwrap_or(only));
                self.write_selected(projection, None, file, rows)?
            }
            many => {
                let total: usize = many.iter().map(|slice| slice.len()).sum();
                let mut merged = Vec::with_capacity(total);
                for slice in many {
                    merged.extend_from_slice(slice);
                }
                merged.sort_unstable();
                merged.dedup();
                let filtered = filter_slice_positions(projection.form, &merged, slices_view)?;
                let rows = RowSelection::Positions(filtered.as_deref().unwrap_or(&merged));
                self.write_selected(projection, None, file, rows)?
            }
        };
        Ok(BucketMaterialize::Matched(BucketedTable {
            table,
            column: logical_column,
        }))
    }

    fn project(
        mut self,
        projection: NativeProjection<'_>,
        extent: NativeExtent,
        file: CellWord,
        positions: &[Position],
    ) -> Result<Self::Table, OperatorFault> {
        let limit = usize::from(self.visible_limit(extent)?);
        match projection.form {
            TreeForm::Elements => {
                if projection_projects(projection, 1.into()) {
                    self.validate_tree_kinds()?;
                }
                if projection_projects(projection, 2.into()) {
                    self.validate_tree_spans(extent)?;
                }
            }
            TreeForm::Places if projects_places_coord(projection) => {
                self.validate_places_spans(extent)?;
            }
            TreeForm::Places | TreeForm::Edges | TreeForm::TokenLinks => {}
        }
        for &at in positions {
            if !usize::try_from(u32::from(at)).is_ok_and(|idx| idx < limit) {
                return Err(OperatorFault::ShapeMismatch);
            }
        }
        let slices = ElementSlices::from(self.inputs.tree());
        let filtered = filter_slice_positions(projection.form, positions, slices)?;
        let rows = RowSelection::Positions(filtered.as_deref().unwrap_or(positions));
        self.write_selected(projection, None, file, rows)
    }

    fn validate_empty(
        mut self,
        projection: NativeProjection<'_>,
        extent: NativeExtent,
    ) -> Result<(), OperatorFault> {
        let _width = NativeWidth::try_from(projection)?;
        match projection.form {
            TreeForm::Elements => {
                if projection_projects(projection, 1.into()) {
                    self.validate_tree_kinds()?;
                }
                if projection_projects(projection, 2.into()) {
                    self.validate_tree_spans(extent)?;
                }
            }
            TreeForm::Places if projects_places_coord(projection) => {
                self.validate_places_spans(extent)?;
            }
            TreeForm::Places | TreeForm::Edges | TreeForm::TokenLinks => {}
        }
        Ok(())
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

    /// Validate once per file that all present grammar kinds fit within `kind_words`.
    fn validate_tree_kinds(&mut self) -> Result<(), OperatorFault> {
        validate_tree_kinds_cached(self.buffers.0, self.inputs)
    }

    /// Validate once per file extent that all `AsWritten` text-carrying token spans lie within `source`.
    fn validate_tree_spans(&mut self, extent: NativeExtent) -> Result<(), OperatorFault> {
        validate_tree_spans_cached(self.buffers.0, self.inputs, &*self.resources, extent)
    }

    /// Validate once per file extent that all non-absent `Places` spans lie within `source`.
    fn validate_places_spans(&mut self, extent: NativeExtent) -> Result<(), OperatorFault> {
        validate_places_spans_cached(self.buffers.0, self.inputs, &*self.resources, extent)
    }

    /// Collect matching slices directly from the original tree.
    fn bucket_slices(
        &mut self,
        form: TreeForm,
        extent: NativeExtent,
        required: &[LiteralWord],
    ) -> Result<Option<Vec<&'a [Position]>>, OperatorFault> {
        let tree = self.inputs.tree();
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
                self.validate_tree_kinds()?;
                if required.is_empty() {
                    return Ok(Some(slices));
                }
                let kind_words = self.inputs.kind_words();
                if let [single] = required {
                    let target = single.0;
                    for (code, word) in kind_words.iter().enumerate() {
                        if u64::from(*word) == target
                            && let Ok(code) = u16::try_from(code)
                        {
                            let slice = cut_positions(&tree[KindBits::from(code)], extent, limit);
                            if !slice.is_empty() {
                                slices.push(slice);
                            }
                        }
                    }
                } else {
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
            }
            TreeForm::Edges => {
                if let TextLookup::Found(empty_id) = self.resources.find_word([].as_slice().into())
                {
                    let empty_word = LiteralWord(u64::from(u32::from(empty_id)));
                    if required.binary_search(&empty_word).is_ok() {
                        return Ok(None);
                    }
                }
                if required.is_empty() {
                    return Ok(Some(slices));
                }
                let field_words = match self.inputs.field_words() {
                    TraversalFieldWords::Fixed(words) | TraversalFieldWords::File(words) => words,
                };
                if let [single] = required {
                    let target = single.0;
                    for (code, word) in field_words.iter().enumerate() {
                        if u64::from(*word) == target
                            && let Ok(code) = u16::try_from(code)
                        {
                            let slice = cut_positions(&tree[FieldCode::from(code)], extent, limit);
                            if !slice.is_empty() {
                                slices.push(slice);
                            }
                        }
                    }
                } else {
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
            }
            TreeForm::Places | TreeForm::TokenLinks => return Ok(None),
        }
        Ok(Some(slices))
    }

    /// Return or intern the empty-string dictionary word once per active file.
    fn cached_empty_word(&mut self, cached_empty: &mut Option<CellWord>) -> CellWord {
        if let Some(word) = *cached_empty {
            return word;
        }
        let word = CellWord::from(u64::from(u32::from(
            self.resources.intern_word([].as_slice().into()),
        )));
        *cached_empty = Some(word);
        self.buffers.0.scratch.empty_word = Some(word);
        word
    }

    /// Validate `AsWritten` token spans for an unused `Elements` text column.
    fn validate_unused_text_spans(
        &mut self,
        rows: RowSelection<'_>,
        extent: Option<NativeExtent>,
        slices: ElementSlices<'_>,
    ) -> Result<(), OperatorFault> {
        if let (RowSelection::Contiguous(_), Some(extent)) = (rows, extent) {
            return self.validate_tree_spans(extent);
        }
        let tree = self.inputs.tree();
        let text_kinds = self.inputs.text_kinds();
        let reader = self.inputs.tree_reader();
        let source = self.resources.source();
        match rows {
            RowSelection::Contiguous(len) => {
                for idx in 0..len {
                    let kind = usize::from(u16::from(
                        slices.kinds.get(idx).copied().unwrap_or_default(),
                    ));
                    if text_kinds.get(kind) == Some(&TextCarriage::Carries) {
                        let at = Position::from(
                            u32::try_from(idx).map_err(|_overflow| OperatorFault::ShapeMismatch)?,
                        );
                        if matches!(reader.decoded_of(tree, at), TokenText::AsWritten) {
                            let _checked = spelling(source, span_at(slices.spans, at))?;
                        }
                    }
                }
            }
            RowSelection::Positions(positions) => {
                for &at in positions {
                    let idx = usize::try_from(u32::from(at)).unwrap_or(usize::MAX);
                    let kind = usize::from(u16::from(
                        slices.kinds.get(idx).copied().unwrap_or_default(),
                    ));
                    if text_kinds.get(kind) == Some(&TextCarriage::Carries)
                        && matches!(reader.decoded_of(tree, at), TokenText::AsWritten)
                    {
                        let _checked = spelling(source, span_at(slices.spans, at))?;
                    }
                }
            }
        }
        Ok(())
    }

    /// Encode one `Elements` token spelling column directly from tree slices, caching interned words per file.
    fn fill_elements_text(
        &mut self,
        rows: RowSelection<'_>,
        slices: ElementSlices<'_>,
        cached_empty: &mut Option<CellWord>,
        field: &mut Vec<CellWord>,
    ) -> Result<(), OperatorFault> {
        let tree = self.inputs.tree();
        let text_kinds = self.inputs.text_kinds();
        let reader = self.inputs.tree_reader();
        let elem_count = slices.kinds.len();
        let epoch = self.buffers.0.scratch.element_words.epoch;
        let mut encode_at = |at: Position, kind: KindBits| -> Result<CellWord, OperatorFault> {
            if text_kinds.get(usize::from(u16::from(kind))) != Some(&TextCarriage::Carries) {
                return Ok(self.cached_empty_word(cached_empty));
            }
            let idx = usize::try_from(u32::from(at)).unwrap_or(usize::MAX);
            if let Some(slot) = self.buffers.0.scratch.element_words.slots.get(idx)
                && slot.epoch == epoch
            {
                return Ok(slot.word);
            }
            let word = match reader.decoded_of(tree, at) {
                TokenText::Decoded(text) => {
                    let bytes = <&str>::from(text).as_bytes();
                    if bytes.is_empty() {
                        self.cached_empty_word(cached_empty)
                    } else {
                        u64::from(u32::from(self.resources.intern_word(bytes.into()))).into()
                    }
                }
                TokenText::AsWritten => {
                    let bytes = spelling(self.resources.source(), span_at(slices.spans, at))?;
                    let raw = <&[u8]>::from(bytes);
                    if raw.is_empty() {
                        self.cached_empty_word(cached_empty)
                    } else {
                        let scratch = &mut self.buffers.0.scratch.spelling.0;
                        scratch.clear();
                        scratch.extend_from_slice(raw);
                        u64::from(u32::from(
                            self.resources.intern_word(scratch.as_slice().into()),
                        ))
                        .into()
                    }
                }
            };
            let slots = &mut self.buffers.0.scratch.element_words.slots;
            if idx < elem_count {
                if slots.len() < elem_count {
                    slots.resize(
                        elem_count,
                        ElementWordSlot {
                            epoch: FileTextEpoch(0),
                            word: CellWord::from(0_u64),
                        },
                    );
                }
                if let Some(slot) = slots.get_mut(idx) {
                    *slot = ElementWordSlot { epoch, word };
                }
            }
            Ok(word)
        };
        match rows {
            RowSelection::Contiguous(len) => {
                for idx in 0..len {
                    let at = Position::from(
                        u32::try_from(idx).map_err(|_overflow| OperatorFault::ShapeMismatch)?,
                    );
                    let kind = slices.kinds.get(idx).copied().unwrap_or_default();
                    field.push(encode_at(at, kind)?);
                }
            }
            RowSelection::Positions(positions) => {
                for &at in positions {
                    let idx = usize::try_from(u32::from(at)).unwrap_or(usize::MAX);
                    let kind = slices.kinds.get(idx).copied().unwrap_or_default();
                    field.push(encode_at(at, kind)?);
                }
            }
        }
        Ok(())
    }

    /// Encode one `Places` line or byte-column coordinate column with a single line-table build.
    fn fill_places_coord(
        &mut self,
        rows: RowSelection<'_>,
        slices: ElementSlices<'_>,
        physical: u32,
        field: &mut Vec<CellWord>,
    ) -> Result<(), OperatorFault> {
        let source = self.resources.source();
        let source_len = <&[u8]>::from(source).len();
        let starts = &mut self.buffers.0.scratch.lines;
        if starts.is_empty() {
            starts.extend(line_starts(source));
        }
        let is_line = matches!(physical, 3 | 4);
        let is_start = matches!(physical, 3 | 7);
        let coord_of = |span: ByteSpan| -> Result<CellWord, OperatorFault> {
            let offset = usize::try_from(u32::from(if is_start { span.start } else { span.end }))
                .map_err(|_overflow| OperatorFault::InvalidSpan)?;
            if offset > source_len {
                return Err(OperatorFault::InvalidSpan);
            }
            let line = starts.partition_point(|start| usize::from(*start) <= offset);
            let coordinate = if is_line {
                line
            } else {
                let start = line
                    .checked_sub(1)
                    .and_then(|idx| starts.get(idx))
                    .ok_or(OperatorFault::InvalidSpan)?;
                offset - usize::from(*start)
            };
            u64::try_from(coordinate)
                .map_err(|_cause| OperatorFault::InvalidSpan)
                .map(CellWord::from)
        };
        match rows {
            RowSelection::Contiguous(len) => {
                for idx in 0..len {
                    let span = slices.spans.get(idx).copied().unwrap_or(ByteSpan {
                        start: Offset::from(0),
                        end: Offset::from(0),
                    });
                    field.push(coord_of(span)?);
                }
            }
            RowSelection::Positions(positions) => {
                for &at in positions {
                    field.push(coord_of(span_at(slices.spans, at))?);
                }
            }
        }
        Ok(())
    }

    /// Fill one `Elements` grammar-kind column directly from tree kind slices.
    fn fill_elements_kind(
        &self,
        rows: RowSelection<'_>,
        slices: ElementSlices<'_>,
        field: &mut Vec<CellWord>,
    ) -> Result<(), OperatorFault> {
        let kind_words = self.inputs.kind_words();
        match rows {
            RowSelection::Contiguous(len) if slices.kinds.len() >= len => {
                for &kind in slices.kinds.get(..len).unwrap_or_default() {
                    let &word = kind_words
                        .get(usize::from(u16::from(kind)))
                        .ok_or(OperatorFault::Unbound)?;
                    field.push(word);
                }
            }
            RowSelection::Contiguous(len) => {
                for idx in 0..len {
                    let kind = slices.kinds.get(idx).copied().unwrap_or_default();
                    let &word = kind_words
                        .get(usize::from(u16::from(kind)))
                        .ok_or(OperatorFault::Unbound)?;
                    field.push(word);
                }
            }
            RowSelection::Positions(positions) => {
                for &at in positions {
                    let idx = usize::try_from(u32::from(at)).unwrap_or(usize::MAX);
                    let kind = slices.kinds.get(idx).copied().unwrap_or_default();
                    let &word = kind_words
                        .get(usize::from(u16::from(kind)))
                        .ok_or(OperatorFault::Unbound)?;
                    field.push(word);
                }
            }
        }
        Ok(())
    }

    /// Fill one `Edges` parent, ordinal, or field-name column directly from tree slices.
    fn fill_edges_column(
        &mut self,
        physical: u32,
        rows: RowSelection<'_>,
        slices: ElementSlices<'_>,
        cached_empty: &mut Option<CellWord>,
        field: &mut Vec<CellWord>,
    ) -> Result<(), OperatorFault> {
        match physical {
            0 => match rows {
                RowSelection::Contiguous(len) => {
                    for idx in 0..len {
                        let fallback = Position::from(
                            u32::try_from(idx).map_err(|_overflow| OperatorFault::ShapeMismatch)?,
                        );
                        let parent = slices.parents.get(idx).copied().unwrap_or(fallback);
                        field.push(u64::from(u32::from(parent)).into());
                    }
                }
                RowSelection::Positions(positions) => {
                    field.extend(positions.iter().map(|&at| {
                        let idx = usize::try_from(u32::from(at)).unwrap_or(usize::MAX);
                        let parent = slices.parents.get(idx).copied().unwrap_or(at);
                        CellWord::from(u64::from(u32::from(parent)))
                    }));
                }
            },
            2 => match rows {
                RowSelection::Contiguous(len) => {
                    for idx in 0..len {
                        let ord = slices
                            .ordinals
                            .get(idx)
                            .map_or(0_u32, |&ordinal| u32::from(ordinal));
                        field.push(u64::from(ord).into());
                    }
                }
                RowSelection::Positions(positions) => {
                    field.extend(positions.iter().map(|&at| {
                        let idx = usize::try_from(u32::from(at)).unwrap_or(usize::MAX);
                        let ord = slices
                            .ordinals
                            .get(idx)
                            .map_or(0_u32, |&ordinal| u32::from(ordinal));
                        CellWord::from(u64::from(ord))
                    }));
                }
            },
            3 => {
                let field_words = match self.inputs.field_words() {
                    TraversalFieldWords::Fixed(words) | TraversalFieldWords::File(words) => words,
                };
                match rows {
                    RowSelection::Contiguous(len) => {
                        for idx in 0..len {
                            let code = slices
                                .fields
                                .get(idx)
                                .copied()
                                .unwrap_or(FieldCode::NO_FIELD);
                            let word = match field_words.get(usize::from(u16::from(code))) {
                                Some(&word) => word,
                                None => self.cached_empty_word(cached_empty),
                            };
                            field.push(word);
                        }
                    }
                    RowSelection::Positions(positions) => {
                        for &at in positions {
                            let idx = usize::try_from(u32::from(at)).unwrap_or(usize::MAX);
                            let code = slices
                                .fields
                                .get(idx)
                                .copied()
                                .unwrap_or(FieldCode::NO_FIELD);
                            let word = match field_words.get(usize::from(u16::from(code))) {
                                Some(&word) => word,
                                None => self.cached_empty_word(cached_empty),
                            };
                            field.push(word);
                        }
                    }
                }
            }
            _ => return Err(OperatorFault::ShapeMismatch),
        }
        Ok(())
    }

    /// Fill one projected physical column in column-major order.
    fn fill_column(
        &mut self,
        form: TreeForm,
        physical: u32,
        file: CellWord,
        rows: RowSelection<'_>,
        cached_empty: &mut Option<CellWord>,
        field: &mut Vec<CellWord>,
    ) -> Result<(), OperatorFault> {
        let slices = ElementSlices::from(self.inputs.tree());
        match (form, physical) {
            (TreeForm::Elements | TreeForm::Places, 0) | (TreeForm::Edges, 1) => match rows {
                RowSelection::Contiguous(len) => {
                    let end =
                        u32::try_from(len).map_err(|_overflow| OperatorFault::ShapeMismatch)?;
                    field.extend((0..end).map(|id| CellWord::from(u64::from(id))));
                }
                RowSelection::Positions(positions) => {
                    field.extend(
                        positions
                            .iter()
                            .map(|&at| CellWord::from(u64::from(u32::from(at)))),
                    );
                }
            },
            (TreeForm::Elements, 3) | (TreeForm::Edges, 4) | (TreeForm::Places, 1) => {
                field.resize(rows.len(), file);
            }
            (TreeForm::Elements, 1) => self.fill_elements_kind(rows, slices, field)?,
            (TreeForm::Elements, 2) => {
                self.fill_elements_text(rows, slices, cached_empty, field)?;
            }
            (TreeForm::Elements, 4) | (TreeForm::Places, 2) => match rows {
                RowSelection::Contiguous(len) if slices.spans.len() >= len => {
                    field.extend(
                        slices
                            .spans
                            .get(..len)
                            .unwrap_or_default()
                            .iter()
                            .copied()
                            .map(pack_span),
                    );
                }
                RowSelection::Contiguous(len) => {
                    for idx in 0..len {
                        let span = slices.spans.get(idx).copied().unwrap_or(ByteSpan {
                            start: Offset::from(0),
                            end: Offset::from(0),
                        });
                        field.push(pack_span(span));
                    }
                }
                RowSelection::Positions(positions) => {
                    field.extend(
                        positions
                            .iter()
                            .map(|&at| pack_span(span_at(slices.spans, at))),
                    );
                }
            },
            (TreeForm::Edges, 0 | 2 | 3) => {
                self.fill_edges_column(physical, rows, slices, cached_empty, field)?;
            }
            (TreeForm::Places, 3 | 4 | 7 | 8) => {
                self.fill_places_coord(rows, slices, physical, field)?;
            }
            (TreeForm::Places, 5 | 6) => {
                let is_start = physical == 5;
                match rows {
                    RowSelection::Contiguous(len) => {
                        for idx in 0..len {
                            let span = slices.spans.get(idx).copied().unwrap_or(ByteSpan {
                                start: Offset::from(0),
                                end: Offset::from(0),
                            });
                            let bound = if is_start { span.start } else { span.end };
                            field.push(u64::from(u32::from(bound)).into());
                        }
                    }
                    RowSelection::Positions(positions) => {
                        field.extend(positions.iter().map(|&at| {
                            let span = span_at(slices.spans, at);
                            let bound = if is_start { span.start } else { span.end };
                            CellWord::from(u64::from(u32::from(bound)))
                        }));
                    }
                }
            }
            _ => return Err(OperatorFault::ShapeMismatch),
        }
        Ok(())
    }

    /// Write projected columns in column-major order for validated tree positions.
    fn write_selected(
        mut self,
        projection: NativeProjection<'_>,
        extent: Option<NativeExtent>,
        file: CellWord,
        rows: RowSelection<'_>,
    ) -> Result<S::Table, OperatorFault> {
        let NativeProjection {
            writer,
            shape,
            form,
            columns,
            used_columns,
        } = projection;
        let NativeWidth(width) = NativeWidth::try_from(projection)?;
        let slices = ElementSlices::from(self.inputs.tree());
        let mut physicals = [ColumnNumber::from(0_u32); 9];
        for (ordinal, slot) in physicals.iter_mut().take(width).enumerate() {
            *slot = match columns.get(ordinal) {
                Some(column) => *column,
                None => u32::try_from(ordinal)
                    .map_err(|_overflow| OperatorFault::ShapeMismatch)?
                    .into(),
            };
        }
        let row_count = rows.len();
        let mut cached_empty = self.buffers.0.scratch.empty_word;
        let mut out = Y::Session::from((self.writers, FrameLoan(&mut *self.buffers.0)))
            .temporary_writer(writer, shape, row_count.into())?;
        if width == 0 {
            for _ in 0..row_count {
                out.row(&[]);
            }
            let table = out.finish();
            self.buffers.0.scratch.temporaries.push(table.clone());
            return Ok(table);
        }
        let mut fields = Vec::with_capacity(width);
        let mut fault: Option<OperatorFault> = None;
        for ordinal in 0..width {
            let physical = u32::from(
                physicals
                    .get(ordinal)
                    .copied()
                    .ok_or(OperatorFault::ShapeMismatch)?,
            );
            let mut field = TableFillServicePort::take(&mut out);
            let result = if used_columns != ColumnMask::ALL
                && ordinal < 64
                && (used_columns.0 & (1_u64 << ordinal)) == 0
            {
                let check = if form == TreeForm::Elements && physical == 2 {
                    self.validate_unused_text_spans(rows, extent, slices)
                } else {
                    Ok(())
                };
                if check.is_ok() {
                    field.resize(row_count, CellWord::from(0_u64));
                }
                check
            } else {
                field.reserve(row_count);
                self.fill_column(form, physical, file, rows, &mut cached_empty, &mut field)
            };
            fields.push(field);
            if let Err(err) = result {
                fault = Some(err);
                break;
            }
        }
        if let Some(err) = fault {
            let filled = fields.len();
            for mut field in fields {
                field.clear();
                TableFillServicePort::column(&mut out, field);
            }
            for _ in filled..width {
                let mut empty = TableFillServicePort::take(&mut out);
                empty.clear();
                TableFillServicePort::column(&mut out, empty);
            }
            let table = out.finish();
            self.buffers.0.store.release(table);
            return Err(err);
        }
        for field in fields {
            TableFillServicePort::column(&mut out, field);
        }
        let table = out.finish();
        self.buffers.0.scratch.temporaries.push(table.clone());
        Ok(table)
    }
}
