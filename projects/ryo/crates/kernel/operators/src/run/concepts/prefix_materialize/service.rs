//! Lazy on-demand table materialization from `PrefixScratch` hit positions (single- and multi-register).
use super::types::{MatchSource, PendingMatcher, WriteSpec};
use crate::compare::types::LiteralWord;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::file_resources::types::OpenFileBytes;
use crate::frame_owner::types::FrameLoan;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::project_kernel::interface::ProjectKernelServicePort as _;
use crate::kernels::concepts::unary_binding::interface::ProjectionBinding;
use crate::kernels::concepts::unary_binding::interface::ProjectionOutput;
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::prefix::types::PrefixResolution;
use crate::prefix::types::{MatcherEvalStatus, MatcherFileState};
use crate::prepare::concepts::prefix::types::{
    ChildCountSpec, MatcherPlan, PrefixDedup, PrefixMatcher, PrefixMaterializeMode,
    PrefixNodeBinding, PrefixOutCol, PrefixPhysicalCol,
};
use crate::prepare::types::PreparedProgram;
use crate::run::concepts::prefix_match::interface::PrefixMatchServicePort;
use crate::run::concepts::prefix_match::types::{ChildCountOutcome, GuardEvalCtx};
use crate::run::concepts::prefix_materialize::interface::{
    PrefixMaterializeServicePort, PrefixWriterServicePort,
};
use crate::run::concepts::prefix_materialize::types::{
    HitColumns, HitLayout, KindPositions, ProjectedWord, VisiblePostings,
};
use crate::run::concepts::prefix_pattern_eval::interface::{
    PatternFileServicePort as _, PrefixPatternEvalServicePort,
};
use crate::run::concepts::prefix_pattern_eval::types::{AnchorBudget, PatternState};
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use crate::run::concepts::row_groups::schema::AggregateCount;
use crate::run::concepts::writers::interface::{WriterSessionServicePort as _, WritersServicePort};
use crate::run::types::FileBuffers;
use crate::run::types::{
    ElementWordSlot, FileTextEpoch, NativeExtent, NodeTable, PrefixPassInput, SourceSpelling,
    TextCarriage, WriterSlot,
};
use crate::steps::schema::NodeAddress;
use crate::steps::types::PlanNodeId;
use instrumentation::Instruments;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{ByteSpan, CellWord, Offset, Position, RowCount};
use ryo_table::table_fill::interface::TableFillServicePort;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort as _;
use ryo_tree::tree_read::types::{
    Element, ElementSlices, FieldCode, FileSummary, KindBits, Presence, TokenText,
};
use std::borrow::Cow;
use std::ops::Index;

/// Encode a byte span into its packed 64-bit table cell representation.
#[inline]
fn pack_span(span: ByteSpan) -> CellWord {
    ((u64::from(u32::from(span.start)) << u32::BITS) | u64::from(u32::from(span.end))).into()
}

/// Read the byte span of `at` from contiguous tree span slices.
#[inline]
fn slice_span(spans: &[ByteSpan], at: Position) -> ByteSpan {
    let idx = usize::try_from(u32::from(at)).unwrap_or(usize::MAX);
    spans.get(idx).copied().unwrap_or(ByteSpan {
        start: Offset::from(0),
        end: Offset::from(0),
    })
}

/// Derive the tuple layout and validation policy for a direct projection.
fn direct_write_spec<'a>(
    program: &'a PreparedProgram,
    node: PlanNodeId,
    matcher: &'a PrefixMatcher,
    binding: &'a PrefixNodeBinding,
    extent: NativeExtent,
    file: CellWord,
) -> WriteSpec<'a> {
    let bound = Index::index(program.as_ref(), node);
    let layout = HitLayout::from((matcher, binding.output.as_ref()));
    WriteSpec {
        program: &program.as_ref().prefix,
        node,
        shape: &bound.shape,
        output: &binding.output,
        child_counts: layout.child_counts,
        stride: layout.stride,
        dedup: binding.dedup,
        validate_base_text: layout.validate_base_text,
        extent,
        file,
    }
}

/// Projects resolved matches into worker tables.
#[derive(Clone)]
pub(super) struct PrefixMaterializeService<I, M, P, G, Y> {
    /// Output preparation selected for each file.
    writers: Y,
    /// Worker recorder.
    instruments: I,
    /// Syntax operations for this worker.
    pass: M,
    /// Evaluation of deferred patterns.
    patterns: P,
    /// Grouping for distinct projections.
    groups: G,
}
impl<I, M, P, G, Y: WritersServicePort> PrefixMaterializeService<I, M, P, G, Y>
where
    I: Instruments,
{
    /// Install the recorder and collaborators before any file is scanned.
    pub(super) const fn new(instruments: I, pass: M, patterns: P, groups: G, writers: Y) -> Self {
        Self {
            writers,
            instruments,
            pass,
            patterns,
            groups,
        }
    }
}

impl<
    I: Instruments,
    M: PrefixMatchServicePort,
    P: PrefixPatternEvalServicePort,
    G: RowGroupsServicePort + ProjectionBinding,
    Y: WritersServicePort,
> PrefixMaterializeServicePort for PrefixMaterializeService<I, M, P, G, Y>
{
    type Kit = I;
    fn observer(&self) -> &I {
        self.operation_observer()
    }
    type Writer<'a, S, R>
        = PrefixWriterService<'a, I, Self, S, R>
    where
        Self: 'a,
        S: Tables + 'a,
        R: FileResourcesServicePort + 'a;
}

impl<'a, I: Instruments, A: PrefixMaterializeServicePort<Kit = I>, S: Tables, R>
    From<(&'a A, FrameLoan<&'a mut FileBuffers<S>>, &'a mut R)>
    for PrefixWriterService<'a, I, A, S, R>
{
    fn from(
        (owner, frame, resources): (&'a A, FrameLoan<&'a mut FileBuffers<S>>, &'a mut R),
    ) -> Self {
        Self::new(owner.observer(), owner, frame, resources)
    }
}

/// A worker loan scoped to a single file dictionary and table store.
pub(super) struct PrefixWriterService<'a, I, A, S: Tables, R> {
    /// Observer already selected for the request.
    instruments: &'a I,
    /// Projection, grouping and pattern policies chosen together by the worker.
    owner: &'a A,
    /// Store and scratch borrowed from the running worker.
    frame: FrameLoan<&'a mut FileBuffers<S>>,
    /// Open file and its dictionary.
    resources: &'a mut R,
}
impl<'a, I: Instruments, A, S: Tables, R> PrefixWriterService<'a, I, A, S, R> {
    /// Bind the caller's store without taking any retained allocations.
    pub(super) const fn new(
        instruments: &'a I,
        owner: &'a A,
        frame: FrameLoan<&'a mut FileBuffers<S>>,
        resources: &'a mut R,
    ) -> Self {
        Self {
            instruments,
            owner,
            frame,
            resources,
        }
    }
}
impl<I: Instruments, M, P, G, Y: WritersServicePort> ObservationServicePort
    for PrefixMaterializeService<I, M, P, G, Y>
{
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.instruments
    }
}
impl<I, M, P, G: RowGroupsServicePort, Y: WritersServicePort> GroupWorkerServicePort
    for PrefixMaterializeService<I, M, P, G, Y>
{
    type Groups = G;
    fn row_groups(&self) -> &G {
        &self.groups
    }
}
impl<
    I: Instruments,
    M: PrefixMatchServicePort,
    P: PrefixPatternEvalServicePort,
    G: RowGroupsServicePort + ProjectionBinding,
    S: Tables,
    R: FileResourcesServicePort,
    Y: WritersServicePort,
> PrefixWriterServicePort<S>
    for PrefixWriterService<'_, I, PrefixMaterializeService<I, M, P, G, Y>, S, R>
{
    /// Check base text even if the output omits the token.
    fn validate_hit(
        &mut self,
        spec: &WriteSpec<'_>,
        tuple: &[Position],
        columns: &HitColumns<'_>,
    ) -> Result<(), OperatorFault> {
        if spec.validate_base_text == Presence::Present
            && let Some(&first) = tuple.first()
        {
            self.owner.pass.validate_text_span(
                columns.tree,
                self.resources.source(),
                columns.text_kinds,
                first,
            )?;
        }
        Ok(())
    }
    fn project_hit<'a>(
        &mut self,
        spec: &WriteSpec<'a>,
        col: PrefixOutCol,
        tuple: &[Position],
        columns: &HitColumns<'a>,
    ) -> Result<CellWord, OperatorFault> {
        match self.owner.decode_hit(
            spec,
            col,
            tuple,
            columns,
            self.resources.source(),
            &mut self.frame.0.scratch.spelling,
        )? {
            ProjectedWord::Ready(word) => Ok(word),
            ProjectedWord::Text(text) => {
                Ok(u64::from(u32::from(self.resources.intern_word(text))).into())
            }
        }
    }
    /// Evaluate a deferred `Pending*` tree-pattern matcher on first demand and return its updated state.
    fn resolve_pending_state(
        &mut self,
        matcher: PendingMatcher<'_>,
        extent: NativeExtent,
        mut state: MatcherFileState,
        inputs: &HitColumns<'_>,
    ) -> Result<PrefixResolution<MatcherFileState>, OperatorFault> {
        let PendingMatcher {
            program,
            matcher_id,
        } = matcher;
        if matches!(
            (state.status, extent),
            (MatcherEvalStatus::PendingOwn, NativeExtent::Own)
                | (MatcherEvalStatus::PendingWhole, NativeExtent::Whole)
        ) {
            let field_words = inputs.field_words;
            let pass_in = PrefixPassInput {
                tree: inputs.tree,
                source: self.resources.source(),
                kind_words: inputs.kind_words,
                field_words,
                text_kinds: inputs.text_kinds,
            };
            let scratch = self.frame.0.scratch.prefix.get_or_insert_default().as_mut();
            P::File::from((&self.owner.patterns, &mut PatternState::from(&mut *scratch)))
                .eval_pending_matcher(program, matcher_id, &pass_in, AnchorBudget::Unbounded)?;
            let mid = usize::try_from(matcher_id.0).unwrap_or(usize::MAX);
            let Some(&resolved) = scratch.states.get(mid) else {
                return Ok(PrefixResolution::Fallback);
            };
            state = resolved;
        }
        Ok(PrefixResolution::Ready(state))
    }

    /// Deduplicate `raw_table` into `spec.node`'s output writer and release `raw_table`.
    fn deduplicate_table(
        &mut self,
        spec: &WriteSpec<'_>,
        raw_table: S::Table,
        room: RowCount,
    ) -> Result<NodeTable<S::Table>, OperatorFault> {
        let selected: Vec<ColumnNumber> = (0..spec.output.len())
            .map(|idx| u32::try_from(idx).map(ColumnNumber::from))
            .collect::<Result<_, _>>()
            .map_err(|_ovf| OperatorFault::ShapeMismatch)?;
        let frame = &mut *self.frame.0;
        let mut dedup_out = Y::Session::from((&self.owner.writers, FrameLoan(&mut *frame)))
            .temporary_writer(WriterSlot::Output(spec.node), spec.shape, room)?;
        let dedup_res = {
            let state = &mut frame.scratch;
            let reader = frame.store.read(&raw_table);
            <G::Output as ProjectionOutput>::Writer::from((
                self.owner,
                &reader,
                &mut dedup_out,
                &mut state.projected,
                &mut state.numbers,
            ))
            .project_distinct(&selected)
        };
        frame.store.release(raw_table);
        let dedup_table = dedup_out.finish();
        if let Err(fault) = dedup_res {
            frame.store.release(dedup_table);
            return Err(fault);
        }
        if usize::from(frame.store.read(&dedup_table).rows()) == 0 {
            frame.store.release(dedup_table);
            return Ok(NodeTable::Empty);
        }
        Ok(NodeTable::Materialized(dedup_table))
    }
    /// Write packed hit tuples (`stride` positions per row) into a new `S::Table`, optionally deduplicating.
    fn write_hit_tuples(
        &mut self,
        inputs: &HitColumns<'_>,
        spec: &WriteSpec<'_>,
        positions: &[Position],
    ) -> Result<NodeTable<S::Table>, OperatorFault> {
        let instruments = self.instruments;
        instruments.measure_result(
            concat!(module_path!(), stringify!(::write_hit_tuples)).into(),
            || {
                let stride = usize::from(spec.stride);
                if stride == 0 || positions.is_empty() {
                    return Ok(NodeTable::Empty);
                }
                let row_count = positions.len() / stride;
                if row_count == 0 {
                    return Ok(NodeTable::Empty);
                }
                let needs_dedup = spec.dedup == PrefixDedup::Distinct && row_count > 1;
                let slot = if needs_dedup {
                    WriterSlot::Source
                } else {
                    WriterSlot::Output(spec.node)
                };
                let mut out =
                    Y::Session::from((&self.owner.writers, FrameLoan::from(&mut self.frame)))
                        .temporary_writer(slot, spec.shape, row_count.into())?;
                let mut fields: Vec<_> =
                    std::iter::repeat_with(|| TableFillServicePort::take(&mut out))
                        .take(spec.output.len())
                        .collect();
                let written = (|| -> Result<(), OperatorFault> {
                    if spec.validate_base_text == Presence::Present {
                        for tuple in positions.chunks_exact(stride) {
                            self.validate_hit(spec, tuple, inputs)?;
                        }
                    }
                    if fields.is_empty() {
                        for _ in 0..row_count {
                            out.row(&[]);
                        }
                        return Ok(());
                    }
                    let mut cached_empty = self.frame.0.scratch.empty_word;
                    for (field, &col) in fields.iter_mut().zip(spec.output) {
                        self.fill_hit_column(
                            spec,
                            col,
                            positions,
                            inputs,
                            &mut cached_empty,
                            field,
                        )?;
                    }
                    Ok(())
                })();
                for mut field in fields {
                    if written.is_err() {
                        field.clear();
                    }
                    TableFillServicePort::column(&mut out, field);
                }
                let raw_table = out.finish();
                if let Err(fault) = written {
                    self.frame.0.store.release(raw_table);
                    return Err(fault);
                }
                if needs_dedup {
                    return self.deduplicate_table(spec, raw_table, row_count.into());
                }
                Ok(NodeTable::Materialized(raw_table))
            },
        )
    }
    /// Lazily materialize a single-node or tree-pattern `node` from `PrefixScratch` if evaluated.
    fn materialize_prefix(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
        source: MatchSource<'_>,
    ) -> Result<PrefixResolution<NodeTable<S::Table>>, OperatorFault> {
        let MatchSource {
            file,
            extent,
            initial,
            columns,
        } = source;
        let inputs = &columns;
        let prefix = &program.as_ref().prefix;
        let Some(binding) = prefix
            .node_to_binding
            .get(NodeAddress::from(node).0)
            .and_then(Option::as_ref)
        else {
            return Ok(PrefixResolution::Fallback);
        };
        let mid = usize::try_from(binding.matcher.0).unwrap_or(usize::MAX);
        let Some(matcher) = prefix.matchers.get(mid) else {
            return Ok(PrefixResolution::Fallback);
        };
        if matches!(matcher.plan, MatcherPlan::Union(_)) {
            return Ok(PrefixResolution::Fallback);
        }
        let PrefixResolution::Ready(state) = self.resolve_pending_state(
            PendingMatcher {
                program: prefix,
                matcher_id: binding.matcher,
            },
            extent,
            initial,
            inputs,
        )?
        else {
            return Ok(PrefixResolution::Fallback);
        };
        if matches!(
            (state.status, extent),
            (MatcherEvalStatus::EmptyOwn, NativeExtent::Own)
                | (MatcherEvalStatus::EmptyWhole, NativeExtent::Whole)
        ) {
            return Ok(PrefixResolution::Ready(NodeTable::Empty));
        }
        if binding.mode != PrefixMaterializeMode::Direct {
            return Ok(PrefixResolution::Fallback);
        }
        let spec = direct_write_spec(program, node, matcher, binding, extent, file);
        match (state.status, extent) {
            (MatcherEvalStatus::HitsOwn, NativeExtent::Own)
            | (MatcherEvalStatus::HitsWhole, NativeExtent::Whole) => {
                let start = usize::try_from(state.hit_start.0).unwrap_or(0);
                let end = usize::try_from(state.hit_end.0).unwrap_or(0);
                let scratch = self.frame.0.scratch.prefix.get_or_insert_default();
                let hit_positions = std::mem::take(&mut scratch.hit_positions);
                let result = self.write_hit_tuples(
                    inputs,
                    &spec,
                    hit_positions.get(start..end).unwrap_or_default(),
                );
                self.frame
                    .0
                    .scratch
                    .prefix
                    .get_or_insert_default()
                    .hit_positions = hit_positions;
                Ok(PrefixResolution::Ready(result?))
            }
            (MatcherEvalStatus::AllKindsOwn, NativeExtent::Own)
            | (MatcherEvalStatus::AllKindsWhole, NativeExtent::Whole) => {
                let MatcherPlan::SingleNode { required_kinds, .. } = &matcher.plan else {
                    return Ok(PrefixResolution::Fallback);
                };
                let positions = KindPositions::from((required_kinds.as_ref(), extent, inputs));
                if positions.0.is_empty() {
                    return Ok(PrefixResolution::Ready(NodeTable::Empty));
                }
                self.write_hit_tuples(inputs, &spec, &positions.0)
                    .map(PrefixResolution::Ready)
            }
            (
                MatcherEvalStatus::Unevaluated
                | MatcherEvalStatus::Fallback
                | MatcherEvalStatus::EmptyOwn
                | MatcherEvalStatus::EmptyWhole
                | MatcherEvalStatus::HitsOwn
                | MatcherEvalStatus::HitsWhole
                | MatcherEvalStatus::MultiOwn
                | MatcherEvalStatus::MultiWhole
                | MatcherEvalStatus::AllKindsOwn
                | MatcherEvalStatus::AllKindsWhole
                | MatcherEvalStatus::PendingOwn
                | MatcherEvalStatus::PendingWhole,
                NativeExtent::Filled | NativeExtent::Own | NativeExtent::Whole,
            ) => Ok(PrefixResolution::Fallback),
        }
    }
}
impl<
    I: Instruments,
    M: PrefixMatchServicePort,
    P: PrefixPatternEvalServicePort,
    G: RowGroupsServicePort + ProjectionBinding,
    S: Tables,
    R: FileResourcesServicePort,
    Y: WritersServicePort,
> PrefixWriterService<'_, I, PrefixMaterializeService<I, M, P, G, Y>, S, R>
{
    /// Return or intern the empty-string dictionary word once per active file.
    fn cached_empty_word(&mut self, cached_empty: &mut Option<CellWord>) -> CellWord {
        if let Some(word) = *cached_empty {
            return word;
        }
        let word = CellWord::from(u64::from(u32::from(
            self.resources.intern_word([].as_slice().into()),
        )));
        *cached_empty = Some(word);
        self.frame.0.scratch.empty_word = Some(word);
        word
    }

    /// Fill one `PrefixPhysicalCol::Text` output column over packed hit tuples, caching interned words per file.
    fn fill_hit_text_column(
        &mut self,
        reg_idx: usize,
        positions: &[Position],
        stride: usize,
        inputs: &HitColumns<'_>,
        cached_empty: &mut Option<CellWord>,
        field: &mut Vec<CellWord>,
    ) -> Result<(), OperatorFault> {
        let slices = ElementSlices::from(inputs.tree);
        let reader = self.owner.pass.reader();
        let elem_count = slices.kinds.len();
        let epoch = self.frame.0.scratch.element_words.epoch;
        for tuple in positions.chunks_exact(stride) {
            let at = *tuple.get(reg_idx).ok_or(OperatorFault::ShapeMismatch)?;
            let idx = usize::try_from(u32::from(at)).unwrap_or(usize::MAX);
            let kind = usize::from(u16::from(
                slices.kinds.get(idx).copied().unwrap_or_default(),
            ));
            if inputs.text_kinds.get(kind) != Some(&TextCarriage::Carries) {
                field.push(self.cached_empty_word(cached_empty));
                continue;
            }
            if let Some(slot) = self.frame.0.scratch.element_words.slots.get(idx)
                && slot.epoch == epoch
            {
                field.push(slot.word);
                continue;
            }
            let word = match reader.decoded_of(inputs.tree, at) {
                TokenText::Decoded(text) => {
                    let bytes = <&str>::from(text).as_bytes();
                    if bytes.is_empty() {
                        self.cached_empty_word(cached_empty)
                    } else {
                        u64::from(u32::from(self.resources.intern_word(bytes.into()))).into()
                    }
                }
                TokenText::AsWritten => {
                    let span = slice_span(slices.spans, at);
                    let start = usize::try_from(u32::from(span.start))
                        .map_err(|_ovf| OperatorFault::InvalidSpan)?;
                    let end = usize::try_from(u32::from(span.end))
                        .map_err(|_ovf| OperatorFault::InvalidSpan)?;
                    let raw = <&[u8]>::from(self.resources.source())
                        .get(start..end)
                        .ok_or(OperatorFault::InvalidSpan)?;
                    if raw.is_empty() {
                        self.cached_empty_word(cached_empty)
                    } else {
                        let spelling = &mut self.frame.0.scratch.spelling.0;
                        spelling.clear();
                        spelling.extend_from_slice(raw);
                        u64::from(u32::from(
                            self.resources.intern_word(spelling.as_slice().into()),
                        ))
                        .into()
                    }
                }
            };
            let slots = &mut self.frame.0.scratch.element_words.slots;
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
            field.push(word);
        }
        Ok(())
    }

    /// Fill one `PrefixOutCol::Tree` column over packed hit tuples using `ElementSlices`.
    fn fill_hit_tree_column(
        &mut self,
        tree_col: (usize, PrefixPhysicalCol),
        spec: &WriteSpec<'_>,
        positions: &[Position],
        inputs: &HitColumns<'_>,
        cached_empty: &mut Option<CellWord>,
        field: &mut Vec<CellWord>,
    ) -> Result<(), OperatorFault> {
        let (reg_idx, phys) = tree_col;
        let stride = usize::from(spec.stride);
        let row_count = positions.len() / stride;
        let slices = ElementSlices::from(inputs.tree);
        field.reserve(row_count);
        match phys {
            PrefixPhysicalCol::File => field.resize(row_count, spec.file),
            PrefixPhysicalCol::Id => {
                for tuple in positions.chunks_exact(stride) {
                    let at = *tuple.get(reg_idx).ok_or(OperatorFault::ShapeMismatch)?;
                    field.push(u64::from(u32::from(at)).into());
                }
            }
            PrefixPhysicalCol::Kind => {
                for tuple in positions.chunks_exact(stride) {
                    let at = *tuple.get(reg_idx).ok_or(OperatorFault::ShapeMismatch)?;
                    let idx = usize::try_from(u32::from(at)).unwrap_or(usize::MAX);
                    let kind = usize::from(u16::from(
                        slices.kinds.get(idx).copied().unwrap_or_default(),
                    ));
                    let &word = inputs.kind_words.get(kind).ok_or(OperatorFault::Unbound)?;
                    field.push(word);
                }
            }
            PrefixPhysicalCol::Span => {
                for tuple in positions.chunks_exact(stride) {
                    let at = *tuple.get(reg_idx).ok_or(OperatorFault::ShapeMismatch)?;
                    field.push(pack_span(slice_span(slices.spans, at)));
                }
            }
            PrefixPhysicalCol::Ordinal => {
                for tuple in positions.chunks_exact(stride) {
                    let at = *tuple.get(reg_idx).ok_or(OperatorFault::ShapeMismatch)?;
                    let idx = usize::try_from(u32::from(at)).unwrap_or(usize::MAX);
                    let ord = slices
                        .ordinals
                        .get(idx)
                        .map_or(0_u32, |&ordinal| u32::from(ordinal));
                    field.push(u64::from(ord).into());
                }
            }
            PrefixPhysicalCol::Field => {
                for tuple in positions.chunks_exact(stride) {
                    let at = *tuple.get(reg_idx).ok_or(OperatorFault::ShapeMismatch)?;
                    let idx = usize::try_from(u32::from(at)).unwrap_or(usize::MAX);
                    let code = slices
                        .fields
                        .get(idx)
                        .copied()
                        .unwrap_or(FieldCode::NO_FIELD);
                    let word = match inputs.field_words.get(usize::from(u16::from(code))) {
                        Some(&word) => word,
                        None => self.cached_empty_word(cached_empty),
                    };
                    field.push(word);
                }
            }
            PrefixPhysicalCol::Text => {
                self.fill_hit_text_column(reg_idx, positions, stride, inputs, cached_empty, field)?;
            }
        }
        Ok(())
    }

    /// Fill one projected output column in column-major order from `ElementSlices`.
    fn fill_hit_column(
        &mut self,
        spec: &WriteSpec<'_>,
        col: PrefixOutCol,
        positions: &[Position],
        inputs: &HitColumns<'_>,
        cached_empty: &mut Option<CellWord>,
        field: &mut Vec<CellWord>,
    ) -> Result<(), OperatorFault> {
        let stride = usize::from(spec.stride);
        let row_count = positions.len() / stride;
        match col {
            PrefixOutCol::Const(_, word) => field.resize(row_count, word),
            PrefixOutCol::ConstText(text_id) => {
                let bytes = spec
                    .program
                    .texts
                    .get(usize::try_from(text_id.0).unwrap_or(usize::MAX))
                    .ok_or(OperatorFault::ShapeMismatch)?;
                let word = if bytes.0.is_empty() {
                    self.cached_empty_word(cached_empty)
                } else {
                    u64::from(u32::from(
                        self.resources.intern_word(bytes.0.as_ref().into()),
                    ))
                    .into()
                };
                field.resize(row_count, word);
            }
            PrefixOutCol::ChildCount(reg, spec_idx) => {
                let reg_idx = usize::from(reg.0);
                let count = spec
                    .child_counts
                    .get(usize::from(spec_idx.0))
                    .ok_or(OperatorFault::ShapeMismatch)?;
                let input = PrefixPassInput {
                    tree: inputs.tree,
                    source: self.resources.source(),
                    kind_words: inputs.kind_words,
                    field_words: inputs.field_words,
                    text_kinds: inputs.text_kinds,
                };
                field.reserve(row_count);
                for tuple in positions.chunks_exact(stride) {
                    let at = *tuple.get(reg_idx).ok_or(OperatorFault::ShapeMismatch)?;
                    field.push(self.owner.child_count_word(spec, at, count, &input)?);
                }
            }
            PrefixOutCol::Tree(reg, phys) => {
                self.fill_hit_tree_column(
                    (usize::from(reg.0), phys),
                    spec,
                    positions,
                    inputs,
                    cached_empty,
                    field,
                )?;
            }
        }
        Ok(())
    }
}

impl<I, M: PrefixMatchServicePort, P, G, Y: WritersServicePort>
    PrefixMaterializeService<I, M, P, G, Y>
{
    /// Count visible children satisfying the selected register guard.
    fn child_count_word(
        &self,
        spec: &WriteSpec<'_>,
        at: Position,
        count_spec: &ChildCountSpec,
        input: &PrefixPassInput<'_>,
    ) -> Result<CellWord, OperatorFault> {
        let summary = FileSummary::from(input.tree);
        let own_end = summary.own_end;
        let elem_limit =
            Position::from(u32::try_from(usize::from(summary.elements)).unwrap_or(u32::MAX));
        let has_embedded = if own_end < elem_limit {
            Presence::Present
        } else {
            Presence::Absent
        };
        let (is_own, limit) = if matches!(spec.extent, NativeExtent::Own) {
            (Presence::Present, own_end)
        } else {
            (Presence::Absent, elem_limit)
        };
        let guard_ctx = GuardEvalCtx {
            predicates: &spec.program.predicates,
            input,
            is_own,
            limit,
            has_embedded,
        };
        match self
            .pass
            .count_matching_children(&guard_ctx, at, count_spec)
        {
            ChildCountOutcome::Count(count) => Ok(CellWord::from(AggregateCount(RowCount::from(
                usize::from(count),
            )))),
            ChildCountOutcome::Fallback => Err(OperatorFault::InvalidSpan),
        }
    }

    /// Decode a value while borrowing only the source bytes and caller-owned spelling.
    fn decode_hit<'a>(
        &self,
        spec: &WriteSpec<'a>,
        col: PrefixOutCol,
        tuple: &[Position],
        columns: &HitColumns<'a>,
        source: OpenFileBytes<'_>,
        spelling: &'a mut SourceSpelling,
    ) -> Result<ProjectedWord<'a>, OperatorFault> {
        let (reg, phys) = match col {
            PrefixOutCol::Const(_, word) => return Ok(ProjectedWord::Ready(word)),
            PrefixOutCol::ConstText(text_id) => {
                let bytes = spec
                    .program
                    .texts
                    .get(usize::try_from(text_id.0).unwrap_or(usize::MAX))
                    .ok_or(OperatorFault::ShapeMismatch)?;
                return Ok(ProjectedWord::Text(bytes.0.as_ref().into()));
            }
            PrefixOutCol::ChildCount(reg, spec_idx) => {
                let at = *tuple
                    .get(usize::from(reg.0))
                    .ok_or(OperatorFault::ShapeMismatch)?;
                let count = spec
                    .child_counts
                    .get(usize::from(spec_idx.0))
                    .ok_or(OperatorFault::ShapeMismatch)?;
                let input = PrefixPassInput {
                    tree: columns.tree,
                    source,
                    kind_words: columns.kind_words,
                    field_words: columns.field_words,
                    text_kinds: columns.text_kinds,
                };
                return self
                    .child_count_word(spec, at, count, &input)
                    .map(ProjectedWord::Ready);
            }
            PrefixOutCol::Tree(reg, phys) => (reg, phys),
        };
        let at = *tuple
            .get(usize::from(reg.0))
            .ok_or(OperatorFault::ShapeMismatch)?;
        let row = Element::from((columns.tree, at));
        let kind = usize::from(u16::from(row.kind));
        Ok(match phys {
            PrefixPhysicalCol::Id => ProjectedWord::Ready(u64::from(u32::from(at)).into()),
            PrefixPhysicalCol::Kind => {
                ProjectedWord::Ready(*columns.kind_words.get(kind).ok_or(OperatorFault::Unbound)?)
            }
            PrefixPhysicalCol::File => ProjectedWord::Ready(spec.file),
            PrefixPhysicalCol::Span => ProjectedWord::Ready(
                ((u64::from(u32::from(row.span.start)) << u32::BITS)
                    | u64::from(u32::from(row.span.end)))
                .into(),
            ),
            PrefixPhysicalCol::Ordinal => {
                ProjectedWord::Ready(u64::from(u32::from(row.ordinal)).into())
            }
            PrefixPhysicalCol::Field => columns
                .field_words
                .get(usize::from(u16::from(row.field)))
                .copied()
                .map_or(
                    ProjectedWord::Text([].as_slice().into()),
                    ProjectedWord::Ready,
                ),
            PrefixPhysicalCol::Text
                if columns.text_kinds.get(kind) == Some(&TextCarriage::Carries) =>
            {
                match self.pass.reader().decoded_of(columns.tree, at) {
                    TokenText::Decoded(text) => {
                        ProjectedWord::Text(<&str>::from(text).as_bytes().into())
                    }
                    TokenText::AsWritten => {
                        let start = usize::try_from(u32::from(row.span.start))
                            .map_err(|_ovf| OperatorFault::InvalidSpan)?;
                        let end = usize::try_from(u32::from(row.span.end))
                            .map_err(|_ovf| OperatorFault::InvalidSpan)?;
                        let bytes = <&[u8]>::from(source)
                            .get(start..end)
                            .ok_or(OperatorFault::InvalidSpan)?;
                        spelling.0.clear();
                        spelling.0.extend_from_slice(bytes);
                        ProjectedWord::Text(spelling.0.as_slice().into())
                    }
                }
            }
            PrefixPhysicalCol::Text => ProjectedWord::Text([].as_slice().into()),
        })
    }
}

impl<'a> From<(&[LiteralWord], NativeExtent, &HitColumns<'a>)> for KindPositions<'a> {
    fn from(
        (required_kinds, extent, inputs): (&[LiteralWord], NativeExtent, &HitColumns<'a>),
    ) -> Self {
        let tree = inputs.tree;
        let kind_words = inputs.kind_words;
        let own_end = FileSummary::from(tree).own_end;
        let has_embedded = if usize::try_from(u32::from(own_end)).unwrap_or(usize::MAX)
            < usize::from(FileSummary::from(tree).elements)
        {
            Presence::Present
        } else {
            Presence::Absent
        };
        let mut postings = kind_words
            .iter()
            .enumerate()
            .filter_map(|(code_idx, &word)| {
                if required_kinds
                    .binary_search(&LiteralWord(u64::from(word)))
                    .is_err()
                {
                    return None;
                }
                let Ok(code) = u16::try_from(code_idx) else {
                    return None;
                };
                let VisiblePostings(slice) = VisiblePostings::from((
                    &tree[KindBits::from(code)],
                    extent,
                    own_end,
                    has_embedded,
                ));
                (!slice.is_empty()).then_some(slice)
            });
        let Some(first) = postings.next() else {
            return Self(Cow::Borrowed(&[]));
        };
        let Some(second) = postings.next() else {
            return Self(Cow::Borrowed(first));
        };
        // Keep the first pair inline. Only wider unions need a list of remaining slices.
        let rest: Vec<_> = postings.collect();
        let total =
            first.len() + second.len() + rest.iter().map(|slice| slice.len()).sum::<usize>();
        let mut positions = Vec::with_capacity(total);
        positions.extend_from_slice(first);
        positions.extend_from_slice(second);
        for slice in rest {
            positions.extend_from_slice(slice);
        }
        positions.sort_unstable();
        positions.dedup();
        Self(Cow::Owned(positions))
    }
}

impl<'a> From<(&'a PrefixMatcher, &[PrefixOutCol])> for HitLayout<'a> {
    fn from((matcher, output): (&'a PrefixMatcher, &[PrefixOutCol])) -> Self {
        match &matcher.plan {
            MatcherPlan::SingleNode {
                reads_base_text, ..
            } => Self {
                child_counts: &[],
                stride: 1.into(),
                validate_base_text: if output
                    .iter()
                    .any(|col| matches!(col, PrefixOutCol::Tree(_, PrefixPhysicalCol::Text)))
                {
                    Presence::Absent
                } else {
                    *reads_base_text
                },
            },
            MatcherPlan::TreePattern(pattern) => Self {
                child_counts: &pattern.child_counts,
                stride: pattern.emit_regs.len().into(),
                validate_base_text: Presence::Absent,
            },
            MatcherPlan::Union(_) => Self {
                child_counts: &[],
                stride: 0.into(),
                validate_base_text: Presence::Absent,
            },
        }
    }
}

impl<'a> From<(&'a [Position], NativeExtent, Position, Presence)> for VisiblePostings<'a> {
    fn from(
        (positions, extent, own_end, embedded): (&'a [Position], NativeExtent, Position, Presence),
    ) -> Self {
        if embedded == Presence::Absent || matches!(extent, NativeExtent::Whole) {
            return Self(positions);
        }
        let end = positions.partition_point(|pos| *pos < own_end);
        Self(positions.get(..end).unwrap_or(positions))
    }
}
