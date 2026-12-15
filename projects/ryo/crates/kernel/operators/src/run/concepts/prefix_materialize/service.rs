//! Lazy on-demand table materialization from `PrefixScratch` hit positions (single- and multi-register).

use super::types::WriteSpec;
use crate::compare::types::LiteralWord;
use crate::operator_catalog::collections::operators::interface::ProjectKernel as _;
use crate::operator_catalog::concepts::observation::interface::OperationInstruments;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::concepts::demands::service::plan_index;
use crate::prepare::concepts::prefix::types::{
    ChildCountSpec, MatcherPlan, PrefixDedup, PrefixMaterializeMode, PrefixOutCol,
    PrefixPhysicalCol,
};
use crate::prepare::types::PreparedProgram;
use crate::run::concepts::prefix::types::{MatcherEvalStatus, MatcherFileState};
use crate::run::concepts::prefix_match::service::{
    ChildCountOutcome, GuardEvalCtx, count_matching_children,
};
use crate::run::concepts::prefix_materialize::interface::PrefixTables;
use crate::run::concepts::prefix_pattern_eval::interface::PatternEvaluation as _;
use crate::run::concepts::resources::interface::Resources;
use crate::run::interface::PlanInputs;
use crate::run::types::{
    FieldWords, FileBuffers, NativeExtent, NodeTable, RunPhase, TableHandle, TextCarriage,
    WriterSlot,
};
use crate::steps::types::PlanNodeId;

use ryo_table::{
    stored_read::interface::StoredReadServicePort as _,
    table::{
        schema::ColumnNumber,
        types::{CellWord, Count, Position, RowCount},
    },
    table_write::interface::TableWriteServicePort as _,
    worker_tables::interface::WorkerTablesServicePort as Tables,
};
use ryo_tree::tree_read::types::{Presence, TokenText};

/// Slice sorted tree positions to the visible extent (`Own` vs `Whole`).
pub(crate) fn slice_for_extent(
    slice: &[Position],
    extent: NativeExtent,
    own_end: Position,
    has_embedded: Presence,
) -> &[Position] {
    if has_embedded == Presence::Absent || matches!(extent, NativeExtent::Whole) {
        return slice;
    }
    let end = slice.partition_point(|pos| *pos < own_end);
    slice.get(..end).unwrap_or(slice)
}

/// Validate that a `Carries + AsWritten` element span lies inside `source` (`InvalidSpan` otherwise).
pub(crate) fn validate_text_span<T>(
    tree: &ryo_tree::tree_read::types::FileColumns,
    reader: &T,
    source: crate::run::concepts::resources::types::OpenFileBytes<'_>,
    text_kinds: &[TextCarriage],
    at: Position,
) -> Result<(), OperatorFault>
where
    T: ryo_tree::tree_lookup::interface::TreeLookupServicePort,
{
    let kind = usize::from(u16::from(
        ryo_tree::tree_read::types::Element::from((tree, at)).kind,
    ));
    if text_kinds.get(kind) == Some(&TextCarriage::Carries)
        && matches!(reader.decoded_of(tree, at), TokenText::AsWritten)
    {
        let range = ryo_tree::tree_read::types::Element::from((tree, at)).span;
        let start =
            usize::try_from(u32::from(range.start)).map_err(|_ovf| OperatorFault::InvalidSpan)?;
        let end =
            usize::try_from(u32::from(range.end)).map_err(|_ovf| OperatorFault::InvalidSpan)?;
        if <&[u8]>::from(source).get(start..end).is_none() {
            return Err(OperatorFault::InvalidSpan);
        }
    }
    Ok(())
}

/// Evaluate one `ChildCount` output column on matched position `at`.
fn child_count_word<S>(
    spec: &WriteSpec<'_>,
    at: Position,
    count_spec: &ChildCountSpec,
    inputs: &impl PlanInputs<S>,
    resources: &impl Resources,
) -> Result<CellWord, OperatorFault>
where
    S: Tables,
{
    let tree = inputs.tree();
    let own_end = ryo_tree::tree_read::types::FileSummary::from(tree).own_end;
    let elem_limit = Position::from(
        u32::try_from(usize::from(
            ryo_tree::tree_read::types::FileSummary::from(tree).elements,
        ))
        .unwrap_or(u32::MAX),
    );
    let has_embedded = if usize::try_from(u32::from(own_end)).unwrap_or(usize::MAX)
        < usize::from(ryo_tree::tree_read::types::FileSummary::from(tree).elements)
    {
        Presence::Present
    } else {
        Presence::Absent
    };
    let (is_own, limit) = if matches!(spec.extent, NativeExtent::Own) {
        (Presence::Present, own_end)
    } else {
        (Presence::Absent, elem_limit)
    };
    let field_words = match inputs.field_words() {
        FieldWords::Fixed(words) | FieldWords::File(words) => words,
    };
    let pass_in = crate::run::types::PrefixPassInput {
        tree,
        source: resources.source(),
        kind_words: inputs.kind_words(),
        field_words,
        text_kinds: inputs.text_kinds(),
    };
    let pass_in = crate::run::concepts::prefix::service::Scan {
        file: &pass_in,
        reader: inputs.tree_reader(),
    };
    let guard_ctx = GuardEvalCtx {
        predicates: &spec.program.predicates,
        input: &pass_in,
        is_own,
        limit,
        has_embedded,
    };
    match count_matching_children(&guard_ctx, at, count_spec) {
        ChildCountOutcome::Count(count) => {
            Ok(crate::run::concepts::resources::service::count_word(
                RowCount::from(usize::from(count)),
            ))
        }
        ChildCountOutcome::Fallback => Err(OperatorFault::InvalidSpan),
    }
}

/// Decode one [`PrefixOutCol`] from a matched hit tuple `tuple`, interning `Text`/`Field` only on demand.
pub(crate) fn out_word<S>(
    spec: &WriteSpec<'_>,
    col: PrefixOutCol,
    tuple: &[Position],
    buffers: &mut FileBuffers<S>,
    inputs: &impl PlanInputs<S>,
    resources: &mut impl Resources,
) -> Result<CellWord, OperatorFault>
where
    S: Tables,
{
    match col {
        PrefixOutCol::Const(_, word) => return Ok(word),
        PrefixOutCol::ConstText(text_id) => {
            let Some(bytes) = spec
                .program
                .texts
                .get(usize::try_from(text_id.0).unwrap_or(usize::MAX))
            else {
                return Err(OperatorFault::ShapeMismatch);
            };
            let id = resources.intern_word(bytes.0.as_ref().into());
            return Ok(u64::from(u32::from(id)).into());
        }
        PrefixOutCol::ChildCount(slot_reg, spec_idx) => {
            let (Some(&at), Some(count_spec)) = (
                tuple.get(usize::from(slot_reg.0)),
                spec.child_counts.get(usize::from(spec_idx.0)),
            ) else {
                return Err(OperatorFault::ShapeMismatch);
            };
            return child_count_word(spec, at, count_spec, inputs, resources);
        }
        PrefixOutCol::Tree(..) => {}
    }
    let PrefixOutCol::Tree(slot_reg, phys) = col else {
        return Err(OperatorFault::ShapeMismatch);
    };
    let Some(&at) = tuple.get(usize::from(slot_reg.0)) else {
        return Err(OperatorFault::ShapeMismatch);
    };
    let tree = inputs.tree();
    match phys {
        PrefixPhysicalCol::Id => Ok(u64::from(u32::from(at)).into()),
        PrefixPhysicalCol::Kind => inputs
            .kind_words()
            .get(usize::from(u16::from(
                ryo_tree::tree_read::types::Element::from((tree, at)).kind,
            )))
            .copied()
            .ok_or(OperatorFault::Unbound),
        PrefixPhysicalCol::File => Ok(spec.file),
        PrefixPhysicalCol::Span => {
            let range = ryo_tree::tree_read::types::Element::from((tree, at)).span;
            Ok(
                ((u64::from(u32::from(range.start)) << u32::BITS)
                    | u64::from(u32::from(range.end)))
                .into(),
            )
        }
        PrefixPhysicalCol::Ordinal => Ok(u64::from(u32::from(
            ryo_tree::tree_read::types::Element::from((tree, at)).ordinal,
        ))
        .into()),
        PrefixPhysicalCol::Field => {
            let fields = match inputs.field_words() {
                FieldWords::Fixed(words) | FieldWords::File(words) => words,
            };
            Ok(fields
                .get(usize::from(u16::from(
                    ryo_tree::tree_read::types::Element::from((tree, at)).field,
                )))
                .copied()
                .unwrap_or_else(|| {
                    let id = resources.intern_word([].as_slice().into());
                    u64::from(u32::from(id)).into()
                }))
        }
        PrefixPhysicalCol::Text => {
            let kind = usize::from(u16::from(
                ryo_tree::tree_read::types::Element::from((tree, at)).kind,
            ));
            if inputs.text_kinds().get(kind) == Some(&TextCarriage::Carries) {
                match inputs.tree_reader().decoded_of(tree, at) {
                    TokenText::Decoded(text) => {
                        let id = resources.intern_word(<&str>::from(text).as_bytes().into());
                        Ok(u64::from(u32::from(id)).into())
                    }
                    TokenText::AsWritten => {
                        let range = ryo_tree::tree_read::types::Element::from((tree, at)).span;
                        let start = usize::try_from(u32::from(range.start))
                            .map_err(|_ovf| OperatorFault::InvalidSpan)?;
                        let end = usize::try_from(u32::from(range.end))
                            .map_err(|_ovf| OperatorFault::InvalidSpan)?;
                        let Some(bytes) = <&[u8]>::from(resources.source()).get(start..end) else {
                            return Err(OperatorFault::InvalidSpan);
                        };
                        buffers.as_mut().spelling.0.clear();
                        buffers.as_mut().spelling.0.extend_from_slice(bytes);
                        let id =
                            resources.intern_word(buffers.as_ref().spelling.0.as_slice().into());
                        Ok(u64::from(u32::from(id)).into())
                    }
                }
            } else {
                let id = resources.intern_word([].as_slice().into());
                Ok(u64::from(u32::from(id)).into())
            }
        }
    }
}

/// Number of `Position` words stored per hit in `PrefixScratch::hit_positions`.
pub(crate) fn matcher_hit_stride(
    matcher: &crate::prepare::concepts::prefix::types::PrefixMatcher,
) -> Count {
    match &matcher.plan {
        MatcherPlan::SingleNode { .. } => Count::from(1_usize),
        MatcherPlan::TreePattern(pattern) => Count::from(pattern.emit_regs.len()),
        MatcherPlan::Union(_) => Count::from(0_usize),
    }
}

/// Borrow the child-count specs attached to `matcher` (empty for non-`TreePattern` matchers).
pub(crate) fn matcher_child_counts(
    matcher: &crate::prepare::concepts::prefix::types::PrefixMatcher,
) -> &[ChildCountSpec] {
    match &matcher.plan {
        MatcherPlan::TreePattern(pattern) => &pattern.child_counts,
        MatcherPlan::SingleNode { .. } | MatcherPlan::Union(_) => &[],
    }
}

impl<Owner: OperationInstruments> PrefixTables for Owner {
    /// Evaluate a deferred `Pending*` tree-pattern matcher on first demand and return its updated state.
    fn resolve_pending_state<S>(
        &self,
        matcher: super::types::PendingMatcher<'_>,
        extent: NativeExtent,
        mut state: MatcherFileState,
        buffers: &mut FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> Option<MatcherFileState>
    where
        S: Tables,
    {
        let super::types::PendingMatcher {
            program,
            matcher_id,
        } = matcher;
        if matches!(
            (state.status, extent),
            (MatcherEvalStatus::PendingOwn, NativeExtent::Own)
                | (MatcherEvalStatus::PendingWhole, NativeExtent::Whole)
        ) {
            let field_words = match inputs.field_words() {
                FieldWords::Fixed(words) | FieldWords::File(words) => words,
            };
            let pass_in = crate::run::types::PrefixPassInput {
                tree: inputs.tree(),
                source: resources.source(),
                kind_words: inputs.kind_words(),
                field_words,
                text_kinds: inputs.text_kinds(),
            };
            crate::run::concepts::prefix::service::PendingScan::new(
                self.operation_observer(),
                inputs.tree_reader(),
            )
            .eval_pending_matcher(
                program,
                matcher_id,
                &pass_in,
                None,
                buffers.as_mut().prefix_mut(),
            );
            let mid = usize::try_from(matcher_id.0).unwrap_or(usize::MAX);
            state = *buffers.as_ref().prefix_ref()?.states.get(mid)?;
        }
        Some(state)
    }

    /// Deduplicate `raw_table` into `spec.node`'s output writer and release `raw_table`.
    fn deduplicate_table<S>(
        &self,
        buffers: &mut FileBuffers<S>,
        spec: &WriteSpec<'_>,
        raw_table: S::Table,
        room: RowCount,
    ) -> Result<NodeTable<TableHandle<S::Table>>, OperatorFault>
    where
        S: Tables,
    {
        let selected: Vec<ColumnNumber> = (0..spec.output.len())
            .map(|idx| u32::try_from(idx).map(ColumnNumber::from))
            .collect::<Result<_, _>>()
            .map_err(|_ovf| OperatorFault::ShapeMismatch)?;
        let mut dedup_out = crate::run::concepts::writers::service::temporary_writer(
            buffers,
            WriterSlot::Output(spec.node),
            spec.shape,
            room,
        )?;
        let dedup_res = {
            let state = buffers.as_mut();
            let reader = state.store.read(&raw_table);
            self.project(
                &reader,
                &selected,
                &mut dedup_out,
                &mut state.projected,
                &mut state.numbers,
            )
        };
        buffers.as_mut().store.release(raw_table);
        let dedup_table = dedup_out.finish();
        if let Err(fault) = dedup_res {
            buffers.as_mut().store.release(dedup_table);
            return Err(fault);
        }
        if usize::from(buffers.as_ref().store.read(&dedup_table).rows()) == 0 {
            buffers.as_mut().store.release(dedup_table);
            return Ok(NodeTable::Empty);
        }
        Ok(NodeTable::Materialized(TableHandle::Owned(dedup_table)))
    }
    /// Write packed hit tuples (`stride` positions per row) into a new `S::Table`, optionally deduplicating.
    fn write_hit_tuples<S>(
        &self,
        buffers: &mut FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        resources: &mut impl Resources,
        spec: &WriteSpec<'_>,
        positions: &[Position],
    ) -> Result<NodeTable<TableHandle<S::Table>>, OperatorFault>
    where
        S: Tables,
    {
        use instrumentation::Instruments as _;
        self.operation_observer().measure_result(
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
                let mut out = crate::run::concepts::writers::service::temporary_writer(
                    buffers,
                    slot,
                    spec.shape,
                    row_count.into(),
                )?;
                let mut fields: Vec<_> = std::iter::repeat_with(|| {
                    ryo_table::table_fill::interface::TableFillServicePort::take(&mut out)
                })
                .take(spec.output.len())
                .collect();
                let written = (|| -> Result<(), OperatorFault> {
                    for tuple in positions.chunks_exact(stride) {
                        if spec.validate_base_text == Presence::Present
                            && let Some(&first) = tuple.first()
                        {
                            validate_text_span(
                                inputs.tree(),
                                inputs.tree_reader(),
                                resources.source(),
                                inputs.text_kinds(),
                                first,
                            )?;
                        }
                        if fields.is_empty() {
                            out.row(&[]);
                            continue;
                        }
                        for (field, &col) in fields.iter_mut().zip(spec.output) {
                            let word = out_word(spec, col, tuple, buffers, inputs, resources)?;
                            field.push(word);
                        }
                    }
                    Ok(())
                })();
                for mut field in fields {
                    if written.is_err() {
                        field.clear();
                    }
                    ryo_table::table_fill::interface::TableFillServicePort::column(&mut out, field);
                }
                let raw_table = out.finish();
                if let Err(fault) = written {
                    buffers.as_mut().store.release(raw_table);
                    return Err(fault);
                }
                if needs_dedup {
                    return self.deduplicate_table(buffers, spec, raw_table, row_count.into());
                }
                Ok(NodeTable::Materialized(TableHandle::Owned(raw_table)))
            },
        )
    }
    /// Materialize a pure kind-only single-node matcher directly from `FileTree::ids_of_kind`.
    fn materialize_all_kinds<S>(
        &self,
        buffers: &mut FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        resources: &mut impl Resources,
        required_kinds: &[LiteralWord],
        extent: NativeExtent,
        spec: &WriteSpec<'_>,
    ) -> Result<NodeTable<TableHandle<S::Table>>, OperatorFault>
    where
        S: Tables,
    {
        let tree = inputs.tree();
        let kind_words = inputs.kind_words();
        let own_end = ryo_tree::tree_read::types::FileSummary::from(tree).own_end;
        let has_embedded = if usize::try_from(u32::from(own_end)).unwrap_or(usize::MAX)
            < usize::from(ryo_tree::tree_read::types::FileSummary::from(tree).elements)
        {
            Presence::Present
        } else {
            Presence::Absent
        };
        let mut slices: Vec<&[Position]> = Vec::new();
        for (code_idx, &word) in kind_words.iter().enumerate() {
            if required_kinds
                .binary_search(&LiteralWord(u64::from(word)))
                .is_ok()
                && let Ok(code) = u16::try_from(code_idx)
            {
                let slice = slice_for_extent(
                    &tree[ryo_tree::tree_read::types::KindBits::from(code)],
                    extent,
                    own_end,
                    has_embedded,
                );
                if !slice.is_empty() {
                    slices.push(slice);
                }
            }
        }
        match slices.as_slice() {
            [] => Ok(NodeTable::Empty),
            [only] => self.write_hit_tuples(buffers, inputs, resources, spec, only),
            many => {
                let total: usize = many.iter().map(|slice| slice.len()).sum();
                let mut merged = Vec::with_capacity(total);
                for slice in many {
                    merged.extend_from_slice(slice);
                }
                merged.sort_unstable();
                merged.dedup();
                self.write_hit_tuples(buffers, inputs, resources, spec, &merged)
            }
        }
    }
    /// Materialize a resolved prefix matcher state into a [`NodeTable`] (or `Ok(None)` on fallback).
    fn materialize_resolved_state<S>(
        &self,
        matcher: &crate::prepare::concepts::prefix::types::PrefixMatcher,
        state: MatcherFileState,
        spec: &WriteSpec<'_>,
        buffers: &mut FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> Result<Option<NodeTable<TableHandle<S::Table>>>, OperatorFault>
    where
        S: Tables,
    {
        match (state.status, spec.extent) {
            (MatcherEvalStatus::EmptyOwn, NativeExtent::Own)
            | (MatcherEvalStatus::EmptyWhole, NativeExtent::Whole) => Ok(Some(NodeTable::Empty)),
            (MatcherEvalStatus::HitsOwn, NativeExtent::Own)
            | (MatcherEvalStatus::HitsWhole, NativeExtent::Whole) => {
                let start = usize::try_from(state.hit_start.0).unwrap_or(0);
                let end = usize::try_from(state.hit_end.0).unwrap_or(0);
                let hit_positions =
                    std::mem::take(&mut buffers.as_mut().prefix_mut().hit_positions);
                let result = self.write_hit_tuples(
                    buffers,
                    inputs,
                    resources,
                    spec,
                    hit_positions.get(start..end).unwrap_or_default(),
                );
                buffers.as_mut().prefix_mut().hit_positions = hit_positions;
                Ok(Some(result?))
            }
            (MatcherEvalStatus::AllKindsOwn, NativeExtent::Own)
            | (MatcherEvalStatus::AllKindsWhole, NativeExtent::Whole) => {
                let MatcherPlan::SingleNode { required_kinds, .. } = &matcher.plan else {
                    return Ok(None);
                };
                Ok(Some(self.materialize_all_kinds(
                    buffers,
                    inputs,
                    resources,
                    required_kinds,
                    spec.extent,
                    spec,
                )?))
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
            ) => Ok(None),
        }
    }
    /// Lazily materialize a single-node or tree-pattern `node` from `PrefixScratch` if evaluated.
    fn materialize_prefix<S>(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        buffers: &mut FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> Result<Option<NodeTable<TableHandle<S::Table>>>, OperatorFault>
    where
        S: Tables,
    {
        let RunPhase::File(file) = inputs.phase() else {
            return Ok(None);
        };
        let Some(scratch) = buffers.as_ref().prefix_ref() else {
            return Ok(None);
        };
        if scratch.suspended_depth.0 > 0 {
            return Ok(None);
        }
        let prefix = &program.as_ref().prefix;
        let Some(binding) = prefix
            .node_to_binding
            .get(plan_index(node).0)
            .and_then(Option::as_ref)
        else {
            return Ok(None);
        };
        let mid = usize::try_from(binding.matcher.0).unwrap_or(usize::MAX);
        let Some(matcher) = prefix.matchers.get(mid) else {
            return Ok(None);
        };
        if matches!(matcher.plan, MatcherPlan::Union(_)) {
            return Ok(None);
        }
        let initial_state = {
            let Some(&entry) = scratch.states.get(mid) else {
                return Ok(None);
            };
            if entry.epoch != scratch.file_epoch
                || scratch.evaluated_fingerprint != prefix.fingerprint
            {
                return Ok(None);
            }
            entry
        };
        let extent = match (
            inputs.native_extent(matcher.relation),
            matcher.edges_relation.map(|rel| inputs.native_extent(rel)),
        ) {
            (NativeExtent::Own, None | Some(NativeExtent::Own)) => NativeExtent::Own,
            (NativeExtent::Whole, None | Some(NativeExtent::Whole)) => NativeExtent::Whole,
            (
                NativeExtent::Filled | NativeExtent::Own | NativeExtent::Whole,
                None | Some(NativeExtent::Filled | NativeExtent::Own | NativeExtent::Whole),
            ) => return Ok(None),
        };
        let Some(state) = self.resolve_pending_state(
            super::types::PendingMatcher {
                program: prefix,
                matcher_id: binding.matcher,
            },
            extent,
            initial_state,
            buffers,
            inputs,
            resources,
        ) else {
            return Ok(None);
        };
        if matches!(
            (state.status, extent),
            (MatcherEvalStatus::EmptyOwn, NativeExtent::Own)
                | (MatcherEvalStatus::EmptyWhole, NativeExtent::Whole)
        ) {
            return Ok(Some(NodeTable::Empty));
        }
        if binding.mode != PrefixMaterializeMode::Direct {
            return Ok(None);
        }
        let bound = crate::prepare::service::bound_node(program, node);
        let output_has_text = binding
            .output
            .iter()
            .any(|col| matches!(col, PrefixOutCol::Tree(_, PrefixPhysicalCol::Text)));
        let single_reads_base_text = match &matcher.plan {
            MatcherPlan::SingleNode {
                reads_base_text, ..
            } => *reads_base_text,
            MatcherPlan::TreePattern(_) | MatcherPlan::Union(_) => Presence::Absent,
        };
        let spec = WriteSpec {
            program: prefix,
            node,
            shape: &bound.shape,
            output: &binding.output,
            child_counts: matcher_child_counts(matcher),
            stride: matcher_hit_stride(matcher),
            dedup: binding.dedup,
            validate_base_text: if single_reads_base_text == Presence::Present && !output_has_text {
                Presence::Present
            } else {
                Presence::Absent
            },
            extent,
            file,
        };
        self.materialize_resolved_state(matcher, state, &spec, buffers, inputs, resources)
    }
}

use ryo_tree::tree_lookup::interface::TreeLookupServicePort as _;
