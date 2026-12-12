//! Lazy on-demand table materialization from `PrefixScratch` hit positions.

use crate::compare::types::LiteralWord;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::concepts::demands::service::plan_index;
use crate::prepare::concepts::prefix::types::{
    PrefixDedup, PrefixMaterializeMode, PrefixOutCol, PrefixPhysicalCol,
};
use crate::prepare::types::{PlanNodeId, PreparedProgram};
use crate::run::concepts::prefix::types::MatcherEvalStatus;
use crate::run::concepts::resources::interface::Resources;
use crate::run::interface::PlanInputs;
use crate::run::types::{
    FileBuffers, NativeExtent, NodeTable, RunPhase, TableHandle, TextCarriage, WriterSlot,
};
use ryo_symbols::Intern as _;
use ryo_table::{
    CellWord, ColumnNumber, Position, RowCount, Shape, StoredRead as _, TableWrite as _, Tables,
};
use ryo_tree::{Presence, TokenText, TreeRead as _, TreeText as _};

/// Bundled output specification passed to [`write_positions`].
struct WriteSpec<'a> {
    /// Target plan node whose output slot receives the finalized table.
    node: PlanNodeId,
    /// Declared output schema.
    shape: &'a Shape,
    /// Output columns in physical table order.
    output: &'a [PrefixOutCol],
    /// Whether output rows must be deduplicated in encounter order.
    dedup: PrefixDedup,
    /// Whether base text spans must be validated even when `Text` is not projected.
    validate_base_text: Presence,
    /// Active open file word.
    file: CellWord,
}

/// Slice sorted tree positions to the visible extent (`Own` vs `Whole`).
fn slice_for_extent(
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
fn validate_text_span<T>(
    tree: &T,
    source: crate::run::concepts::resources::types::OpenFileBytes<'_>,
    text_kinds: &[TextCarriage],
    at: Position,
) -> Result<(), OperatorFault>
where
    T: ryo_tree::TreeRead,
{
    let kind = usize::from(u16::from(tree.kind_of(at)));
    if text_kinds.get(kind) == Some(&TextCarriage::Carries)
        && matches!(tree.decoded_of(at), TokenText::AsWritten)
    {
        let range = tree.span_of(at);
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

/// Decode one [`PrefixOutCol`] at tree position `at`, interning `Text` only on demand.
fn out_word<S>(
    buffers: &mut FileBuffers<S>,
    inputs: &impl PlanInputs<S>,
    resources: &mut impl Resources,
    col: PrefixOutCol,
    at: Position,
    file: CellWord,
) -> Result<CellWord, OperatorFault>
where
    S: Tables,
{
    let tree = inputs.tree();
    match col {
        PrefixOutCol::Const(_, word) => Ok(word),
        PrefixOutCol::Tree(PrefixPhysicalCol::Id) => Ok(u64::from(u32::from(at)).into()),
        PrefixOutCol::Tree(PrefixPhysicalCol::Kind) => inputs
            .kind_words()
            .get(usize::from(u16::from(tree.kind_of(at))))
            .copied()
            .ok_or(OperatorFault::Unbound),
        PrefixOutCol::Tree(PrefixPhysicalCol::File) => Ok(file),
        PrefixOutCol::Tree(PrefixPhysicalCol::Span) => {
            let range = tree.span_of(at);
            Ok(
                ((u64::from(u32::from(range.start)) << u32::BITS)
                    | u64::from(u32::from(range.end)))
                .into(),
            )
        }
        PrefixOutCol::Tree(PrefixPhysicalCol::Text) => {
            let kind = usize::from(u16::from(tree.kind_of(at)));
            if inputs.text_kinds().get(kind) == Some(&TextCarriage::Carries) {
                match tree.decoded_of(at) {
                    TokenText::Decoded(text) => {
                        let id = resources
                            .symbols()
                            .intern(<&str>::from(text).as_bytes().into());
                        Ok(u64::from(u32::from(id)).into())
                    }
                    TokenText::AsWritten => {
                        let range = tree.span_of(at);
                        let start = usize::try_from(u32::from(range.start))
                            .map_err(|_ovf| OperatorFault::InvalidSpan)?;
                        let end = usize::try_from(u32::from(range.end))
                            .map_err(|_ovf| OperatorFault::InvalidSpan)?;
                        let Some(bytes) = <&[u8]>::from(resources.source()).get(start..end) else {
                            return Err(OperatorFault::InvalidSpan);
                        };
                        buffers.as_mut().spelling.0.clear();
                        buffers.as_mut().spelling.0.extend_from_slice(bytes);
                        let id = resources
                            .symbols()
                            .intern(buffers.as_ref().spelling.0.as_slice().into());
                        Ok(u64::from(u32::from(id)).into())
                    }
                }
            } else {
                let id = resources.symbols().intern([].as_slice().into());
                Ok(u64::from(u32::from(id)).into())
            }
        }
    }
}

/// Deduplicate `raw_table` into `spec.node`'s output writer and release `raw_table`.
fn deduplicate_table<S>(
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
        crate::operator_catalog::collections::operators::project::item::project(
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

/// Write `positions` into a new `S::Table` matching `spec`, optionally deduplicating.
fn write_positions<S>(
    buffers: &mut FileBuffers<S>,
    inputs: &impl PlanInputs<S>,
    resources: &mut impl Resources,
    spec: &WriteSpec<'_>,
    positions: &[Position],
) -> Result<NodeTable<TableHandle<S::Table>>, OperatorFault>
where
    S: Tables,
{
    if positions.is_empty() {
        return Ok(NodeTable::Empty);
    }
    let needs_dedup = spec.dedup == PrefixDedup::Distinct && positions.len() > 1;
    let slot = if needs_dedup {
        WriterSlot::Source
    } else {
        WriterSlot::Output(spec.node)
    };
    let mut out = crate::run::concepts::writers::service::temporary_writer(
        buffers,
        slot,
        spec.shape,
        positions.len().into(),
    )?;
    let mut fields: Vec<_> = std::iter::repeat_with(|| ryo_table::TableFill::take(&mut out))
        .take(spec.output.len())
        .collect();
    let written = (|| -> Result<(), OperatorFault> {
        for &at in positions {
            if spec.validate_base_text == Presence::Present {
                validate_text_span(inputs.tree(), resources.source(), inputs.text_kinds(), at)?;
            }
            if fields.is_empty() {
                out.row(&[]);
                continue;
            }
            for (field, &col) in fields.iter_mut().zip(spec.output) {
                let word = out_word(buffers, inputs, resources, col, at, spec.file)?;
                field.push(word);
            }
        }
        Ok(())
    })();
    for mut field in fields {
        if written.is_err() {
            field.clear();
        }
        ryo_table::TableFill::column(&mut out, field);
    }
    let raw_table = out.finish();
    if let Err(fault) = written {
        buffers.as_mut().store.release(raw_table);
        return Err(fault);
    }
    if needs_dedup {
        return deduplicate_table(buffers, spec, raw_table, positions.len().into());
    }
    Ok(NodeTable::Materialized(TableHandle::Owned(raw_table)))
}

/// Materialize a pure kind-only matcher directly from `FileTree::ids_of_kind`.
fn materialize_all_kinds<S>(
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
    let own_end = tree.own_end();
    let has_embedded = if usize::try_from(u32::from(own_end)).unwrap_or(usize::MAX)
        < usize::from(tree.element_count())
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
            let slice =
                slice_for_extent(tree.ids_of_kind(code.into()), extent, own_end, has_embedded);
            if !slice.is_empty() {
                slices.push(slice);
            }
        }
    }
    match slices.as_slice() {
        [] => Ok(NodeTable::Empty),
        [only] => write_positions(buffers, inputs, resources, spec, only),
        many => {
            let total: usize = many.iter().map(|slice| slice.len()).sum();
            let mut merged = Vec::with_capacity(total);
            for slice in many {
                merged.extend_from_slice(slice);
            }
            merged.sort_unstable();
            merged.dedup();
            write_positions(buffers, inputs, resources, spec, &merged)
        }
    }
}

/// Lazily materialize `node` from `PrefixScratch` if evaluated and compatible with `inputs`.
pub(crate) fn try_materialize<S>(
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
    if buffers.as_ref().prefix.suspended_depth.0 > 0 {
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
    if binding.mode != PrefixMaterializeMode::Direct {
        return Ok(None);
    }
    let mid = usize::try_from(binding.matcher.0).unwrap_or(usize::MAX);
    let Some(matcher) = prefix.matchers.get(mid) else {
        return Ok(None);
    };
    let state = {
        let scratch = &buffers.as_ref().prefix;
        let Some(&entry) = scratch.states.get(mid) else {
            return Ok(None);
        };
        if entry.epoch != scratch.file_epoch || scratch.evaluated_fingerprint != prefix.fingerprint
        {
            return Ok(None);
        }
        entry
    };
    let extent = inputs.native_extent(matcher.relation);
    let bound = crate::prepare::service::bound_node(program, node);
    let output_has_text = binding
        .output
        .iter()
        .any(|col| matches!(col, PrefixOutCol::Tree(PrefixPhysicalCol::Text)));
    let spec = WriteSpec {
        node,
        shape: &bound.shape,
        output: &binding.output,
        dedup: binding.dedup,
        validate_base_text: if matcher.reads_base_text == Presence::Present && !output_has_text {
            Presence::Present
        } else {
            Presence::Absent
        },
        file,
    };

    match (state.status, extent) {
        (MatcherEvalStatus::EmptyOwn, NativeExtent::Own)
        | (MatcherEvalStatus::EmptyWhole, NativeExtent::Whole) => Ok(Some(NodeTable::Empty)),
        (MatcherEvalStatus::HitsOwn, NativeExtent::Own)
        | (MatcherEvalStatus::HitsWhole, NativeExtent::Whole) => {
            let start = usize::try_from(state.hit_start.0).unwrap_or(0);
            let end = usize::try_from(state.hit_end.0).unwrap_or(0);
            let hit_positions = std::mem::take(&mut buffers.as_mut().prefix.hit_positions);
            let result = write_positions(
                buffers,
                inputs,
                resources,
                &spec,
                hit_positions.get(start..end).unwrap_or_default(),
            );
            buffers.as_mut().prefix.hit_positions = hit_positions;
            Ok(Some(result?))
        }
        (MatcherEvalStatus::AllKindsOwn, NativeExtent::Own)
        | (MatcherEvalStatus::AllKindsWhole, NativeExtent::Whole) => {
            Ok(Some(materialize_all_kinds(
                buffers,
                inputs,
                resources,
                &matcher.required_kinds,
                extent,
                &spec,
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
            | MatcherEvalStatus::AllKindsWhole,
            NativeExtent::Filled | NativeExtent::Own | NativeExtent::Whole,
        ) => Ok(None),
    }
}
