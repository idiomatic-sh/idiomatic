//! Read a projected relation directly from the current file's native syntax data.
use super::schema::{
    BucketMaterialize, BucketScan, BucketedTable, KindPredicate, ProjectOptions, Projection,
    SourcePlace, TableRetention,
};
use crate::kernels::concepts::select_plan::schema::ALL_COLUMNS_MASK;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::TreeForm;
use crate::run::concepts::resources::interface::Resources;
use crate::run::interface::PlanInputs;
use crate::run::types::{FieldWords, FileBuffers, NativeExtent, TextCarriage};

use ryo_symbols::Intern as _;
use ryo_table::{CellWord, ColumnNumber, Count, Offset, Position, TableWrite as _, Tables};
use ryo_tree::{TokenText, TreeRead as _, TreeText as _};

/// CR, LF and CRLF each introduce one physical line.
fn location(
    starts: &mut Vec<Count>,
    source: crate::run::concepts::resources::types::OpenFileBytes<'_>,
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

/// Intern one source spelling and return its table word.
fn symbol(resources: &mut impl Resources, bytes: ryo_symbols::TextBytes<'_>) -> CellWord {
    u64::from(u32::from(resources.symbols().intern(bytes))).into()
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
pub(crate) fn projection_projects(
    projection: Projection<'_>,
    physical: ColumnNumber,
) -> ryo_tree::Presence {
    let width = ryo_table::table::service::columns(projection.shape).len();
    let present = if projection.columns.is_empty() {
        usize::try_from(u32::from(physical)).is_ok_and(|index| index < width)
    } else {
        projection.columns.contains(&physical)
    };
    if present {
        ryo_tree::Presence::Present
    } else {
        ryo_tree::Presence::Absent
    }
}

/// Whether a tree token span lies within `source`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SpanValidity {
    /// Byte slice `start..end` is valid inside `source`.
    Valid,
    /// Span endpoints overflow or lie outside `source`.
    Invalid,
}

/// Validate that `[start, end)` indexes a valid slice of `source`.
#[inline]
fn span_in_bounds(
    start: Offset,
    end: Offset,
    source: crate::run::concepts::resources::types::OpenFileBytes<'_>,
) -> SpanValidity {
    let bytes = <&[u8]>::from(source);
    match (
        usize::try_from(u32::from(start)),
        usize::try_from(u32::from(end)),
    ) {
        (Ok(start), Ok(end)) if bytes.get(start..end).is_some() => SpanValidity::Valid,
        _ => SpanValidity::Invalid,
    }
}

/// Validate that every `TextCarriage::Carries` element in `extent` has an in-bounds span,
/// caching the per-file result in `FileBuffers::tree_spans_valid`.
pub(crate) fn validate_tree_text_spans<S>(
    buffers: &mut FileBuffers<S>,
    inputs: &impl PlanInputs<S>,
    resources: &impl Resources,
    extent: NativeExtent,
) -> Result<(), OperatorFault>
where
    S: Tables,
{
    use crate::run::types::TreeSpanValidity;
    let slot = match extent {
        NativeExtent::Own => 0_usize,
        NativeExtent::Whole => 1_usize,
        NativeExtent::Filled => return Ok(()),
    };
    let current = buffers
        .as_ref()
        .tree_spans_valid
        .get(slot)
        .copied()
        .unwrap_or_default();
    match current {
        TreeSpanValidity::Valid => return Ok(()),
        TreeSpanValidity::Invalid => return Err(OperatorFault::InvalidSpan),
        TreeSpanValidity::Unchecked => {}
    }
    let tree = inputs.tree();
    let limit = match extent {
        NativeExtent::Own => tree.own_end(),
        NativeExtent::Whole => Position::from(
            u32::try_from(usize::from(tree.element_count()))
                .map_err(|_overflow| OperatorFault::ShapeMismatch)?,
        ),
        NativeExtent::Filled => return Ok(()),
    };
    let source = resources.source();
    let text_kinds = inputs.text_kinds();
    for kind in ryo_tree::tree_read::service::kinds(tree.kinds_present()) {
        if text_kinds.get(usize::from(u16::from(kind))) != Some(&TextCarriage::Carries) {
            continue;
        }
        for &pos in cut_positions(tree.ids_of_kind(kind), extent, limit) {
            if matches!(tree.decoded_of(pos), TokenText::AsWritten) {
                let range = tree.span_of(pos);
                if span_in_bounds(range.start, range.end, source) == SpanValidity::Invalid {
                    if let Some(entry) = buffers.as_mut().tree_spans_valid.get_mut(slot) {
                        *entry = TreeSpanValidity::Invalid;
                    }
                    return Err(OperatorFault::InvalidSpan);
                }
            }
        }
    }
    if let Some(entry) = buffers.as_mut().tree_spans_valid.get_mut(slot) {
        *entry = TreeSpanValidity::Valid;
    }
    Ok(())
}

/// Collect the matching ordered tree position slices for a kind or field bucket scan.
fn bucket_slices<'a, S, P>(
    inputs: &'a P,
    resources: &mut impl Resources,
    form: TreeForm,
    extent: NativeExtent,
    required: &[crate::compare::types::LiteralWord],
) -> Result<Option<Vec<&'a [Position]>>, OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
    P::Tree: 'a,
{
    use ryo_symbols::Lookup as _;
    let tree = inputs.tree();
    let limit = match extent {
        NativeExtent::Own => tree.own_end(),
        NativeExtent::Whole => Position::from(
            u32::try_from(usize::from(tree.element_count()))
                .map_err(|_overflow| OperatorFault::ShapeMismatch)?,
        ),
        NativeExtent::Filled => return Ok(None),
    };
    let mut slices = Vec::new();
    match form {
        TreeForm::Elements => {
            let kind_words = inputs.kind_words();
            if ryo_tree::tree_read::service::kinds(tree.kinds_present())
                .any(|code| usize::from(u16::from(code)) >= kind_words.len())
            {
                return Err(OperatorFault::Unbound);
            }
            for (code, word) in kind_words.iter().enumerate() {
                let target = crate::compare::types::LiteralWord(u64::from(*word));
                if required.binary_search(&target).is_ok()
                    && let Ok(code) = u16::try_from(code)
                {
                    let slice = cut_positions(tree.ids_of_kind(code.into()), extent, limit);
                    if !slice.is_empty() {
                        slices.push(slice);
                    }
                }
            }
        }
        TreeForm::Edges => {
            if let ryo_symbols::TextLookup::Found(empty_id) =
                resources.symbols().find([].as_slice().into())
            {
                let empty_word = crate::compare::types::LiteralWord(u64::from(u32::from(empty_id)));
                if required.binary_search(&empty_word).is_ok() {
                    return Ok(None);
                }
            }
            let field_words = match inputs.field_words() {
                FieldWords::Fixed(words) | FieldWords::File(words) => words,
            };
            for (code, word) in field_words.iter().enumerate() {
                let target = crate::compare::types::LiteralWord(u64::from(*word));
                if required.binary_search(&target).is_ok()
                    && let Ok(code) = u16::try_from(code)
                {
                    let slice = cut_positions(tree.ids_of_field(code.into()), extent, limit);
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

/// Extract pure single-column grammar-kind predicates (`Test`, `NotEqual`, negative `MemberSet`).
fn extract_kind_predicates<'a>(
    conjuncts: &[&'a crate::compare::types::Scalar],
    source_ordinal: crate::operator_catalog::concepts::tokens::types::SourceOrdinal,
    logical_column: ColumnNumber,
) -> Vec<KindPredicate<'a>> {
    use crate::compare::types::{Comparator, Membership, Scalar};
    use ryo_table::CellKind;
    let is_target = |expr: &Scalar| {
        matches!(
            expr,
            Scalar::Column(src, col, CellKind::Symbol)
                if *src == source_ordinal && *col == logical_column
        )
    };
    let mut preds = Vec::new();
    for &conj in conjuncts {
        match conj {
            Scalar::Test(cmp, left, scope) if is_target(left) => {
                preds.push(KindPredicate::Test(cmp, *scope));
            }
            Scalar::Compare(Comparator::NotEqual, lhs, rhs) => {
                if is_target(lhs)
                    && let Scalar::Value(CellKind::Symbol, word) = rhs.as_ref()
                {
                    preds.push(KindPredicate::NotEqual(*word));
                } else if is_target(rhs)
                    && let Scalar::Value(CellKind::Symbol, word) = lhs.as_ref()
                {
                    preds.push(KindPredicate::NotEqual(*word));
                } else {
                    // Not a symbol-literal inequality against the target kind column.
                }
            }
            Scalar::MemberSet(left, CellKind::Symbol, set, membership)
                if is_target(left)
                    && matches!(membership, Membership::Outside | Membership::OutsidePresent) =>
            {
                preds.push(KindPredicate::MemberSet(set, *membership));
            }
            Scalar::Column(..)
            | Scalar::Value(..)
            | Scalar::Compare(..)
            | Scalar::And(..)
            | Scalar::Or(..)
            | Scalar::Not(_)
            | Scalar::Member(..)
            | Scalar::MemberSet(..)
            | Scalar::Test(..)
            | Scalar::RejectedPattern(..)
            | Scalar::Call(..) => {}
        }
    }
    preds
}

/// Evaluate grammar-kind predicates against `tree.kinds_present()` and collect matching slices.
fn kind_predicate_slices<'a, S, P>(
    buffers: &mut FileBuffers<S>,
    inputs: &'a P,
    resources: &mut impl Resources,
    extent: NativeExtent,
    preds: &[KindPredicate<'_>],
) -> Result<Option<Vec<&'a [Position]>>, OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
    P::Tree: 'a,
{
    use crate::compare::schema::ScalarCell;
    use crate::compare::service::{evaluate_member_set, test_scalar, verdict};
    use crate::compare::types::PredicateOutcome;
    use ryo_table::CellKind;
    let tree = inputs.tree();
    let kind_words = inputs.kind_words();
    if ryo_tree::tree_read::service::kinds(tree.kinds_present())
        .any(|code| usize::from(u16::from(code)) >= kind_words.len())
    {
        return Err(OperatorFault::Unbound);
    }
    let limit = match extent {
        NativeExtent::Own => tree.own_end(),
        NativeExtent::Whole => Position::from(
            u32::try_from(usize::from(tree.element_count()))
                .map_err(|_overflow| OperatorFault::ShapeMismatch)?,
        ),
        NativeExtent::Filled => return Ok(None),
    };
    let mut slices = Vec::new();
    for code in ryo_tree::tree_read::service::kinds(tree.kinds_present()) {
        let Some(&word) = kind_words.get(usize::from(u16::from(code))) else {
            return Err(OperatorFault::Unbound);
        };
        let cell = ScalarCell(CellKind::Symbol, word);
        let holds = preds.iter().all(|pred| match pred {
            KindPredicate::Test(cmp, scope) => {
                verdict(test_scalar(
                    cmp,
                    cell,
                    *scope,
                    Some(&mut buffers.as_mut().answers),
                    resources,
                )) == PredicateOutcome::Holds
            }
            KindPredicate::NotEqual(val) => {
                u64::from(word) != u64::MAX && u64::from(*val) != u64::MAX && word != *val
            }
            KindPredicate::MemberSet(set, membership) => {
                verdict(evaluate_member_set(
                    cell,
                    CellKind::Symbol,
                    set,
                    *membership,
                    resources,
                )) == PredicateOutcome::Holds
            }
        });
        if holds {
            let slice = cut_positions(tree.ids_of_kind(code), extent, limit);
            if !slice.is_empty() {
                slices.push(slice);
            }
        }
    }
    Ok(Some(slices))
}

/// Validate that a native [`Projection`] matches the physical width of its [`TreeForm`].
pub(crate) fn validate_projection(projection: Projection<'_>) -> Result<Count, OperatorFault> {
    let width = ryo_table::table::service::columns(projection.shape).len();
    let physical_width = match projection.form {
        TreeForm::Elements | TreeForm::Edges => 5_u32,
        TreeForm::Places => 9_u32,
        TreeForm::TokenLinks => return Err(OperatorFault::WrongOperation),
    };
    let valid = if projection.columns.is_empty() {
        u32::try_from(width).is_ok_and(|requested| requested <= physical_width)
    } else {
        projection.columns.len() == width
            && projection
                .columns
                .iter()
                .all(|ordinal| u32::from(*ordinal) < physical_width)
    };
    if !valid {
        return Err(OperatorFault::ShapeMismatch);
    }
    Ok(width.into())
}

/// Resolve the logical column ordinal corresponding to `Elements.kind` or `Edges.field`.
fn logical_bucket_column(projection: Projection<'_>) -> Option<ColumnNumber> {
    let target_physical: ColumnNumber = match projection.form {
        TreeForm::Elements => 1_u32.into(),
        TreeForm::Edges => 3_u32.into(),
        TreeForm::Places | TreeForm::TokenLinks => return None,
    };
    let width = ryo_table::table::service::columns(projection.shape).len();
    if projection.columns.is_empty() {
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
    }
}

/// Project one or more sorted position slices into a temporary native table.
fn project_bucket_slices<S>(
    buffers: &mut FileBuffers<S>,
    inputs: &impl PlanInputs<S>,
    resources: &mut impl Resources,
    projection: Projection<'_>,
    options: ProjectOptions,
    slices: &[&[Position]],
) -> Result<Option<S::Table>, OperatorFault>
where
    S: Tables,
{
    match slices {
        [] => {
            let _width = validate_projection(projection)?;
            Ok(None)
        }
        [only] => project_with(
            buffers,
            inputs,
            resources,
            projection,
            options,
            only.iter().copied().map(Ok),
        )
        .map(Some),
        many => {
            let total: usize = many.iter().map(|slice| slice.len()).sum();
            let mut merged = Vec::with_capacity(total);
            for slice in many {
                merged.extend_from_slice(slice);
            }
            merged.sort_unstable();
            merged.dedup();
            project_with(
                buffers,
                inputs,
                resources,
                projection,
                options,
                merged.into_iter().map(Ok),
            )
            .map(Some)
        }
    }
}

/// Materialize only the matching kind or field buckets of a native tree relation when `condition`
/// constrains `syntax-tree.kind` or `syntax-child.field` to a finite set of literal spellings.
pub(crate) fn materialize_bucket<S>(
    buffers: &mut FileBuffers<S>,
    inputs: &impl PlanInputs<S>,
    resources: &mut impl Resources,
    scan: BucketScan<'_>,
) -> Result<BucketMaterialize<S::Table>, OperatorFault>
where
    S: Tables,
{
    use crate::operator_catalog::concepts::select_execution::service::{
        Fallibility, flatten_conjuncts, has_fallible, required_column_words,
    };
    let BucketScan {
        projection,
        extent,
        file,
        source_ordinal,
        condition,
        max_bucket_rows,
        used_columns,
    } = scan;
    if has_fallible(condition) == Fallibility::Fallible {
        return Ok(BucketMaterialize::Declined);
    }
    let Some(logical_column) = logical_bucket_column(projection) else {
        return Ok(BucketMaterialize::Declined);
    };
    let mut conjuncts = Vec::new();
    flatten_conjuncts(condition, &mut conjuncts);
    let (slices, satisfied_col) = if let Some(required) =
        required_column_words(&conjuncts, source_ordinal, logical_column)
    {
        let Some(slices) = bucket_slices(inputs, resources, projection.form, extent, &required)?
        else {
            return Ok(BucketMaterialize::Declined);
        };
        (slices, Some(logical_column))
    } else if projection.form == TreeForm::Elements {
        let preds = extract_kind_predicates(&conjuncts, source_ordinal, logical_column);
        if preds.is_empty() {
            return Ok(BucketMaterialize::Declined);
        }
        let _width = validate_projection(projection)?;
        if projection_projects(projection, 2.into()) == ryo_tree::Presence::Present {
            validate_tree_text_spans(buffers, inputs, resources, extent)?;
        }
        let Some(slices) = kind_predicate_slices(buffers, inputs, resources, extent, &preds)?
        else {
            return Ok(BucketMaterialize::Declined);
        };
        (slices, None)
    } else {
        return Ok(BucketMaterialize::Declined);
    };
    if let Some(budget) = max_bucket_rows {
        let total: usize = slices.iter().map(|slice| slice.len()).sum();
        if total >= usize::from(budget) {
            return Ok(BucketMaterialize::Declined);
        }
    }
    let options = ProjectOptions {
        file,
        used_columns,
        retention: TableRetention::Temporary,
    };
    match project_bucket_slices(buffers, inputs, resources, projection, options, &slices)? {
        None => Ok(BucketMaterialize::Empty),
        Some(table) => Ok(BucketMaterialize::Matched(BucketedTable {
            table,
            column: satisfied_col,
        })),
    }
}

/// Project only the requested physical columns. Text interning can borrow a decoded spelling from
/// the tree. A source spelling crosses the two different borrows of Resources in reusable scratch.
pub(crate) fn materialize<S>(
    buffers: &mut FileBuffers<S>,
    inputs: &impl PlanInputs<S>,
    resources: &mut impl Resources,
    projection: Projection<'_>,
    extent: NativeExtent,
    file: CellWord,
) -> Result<S::Table, OperatorFault>
where
    S: Tables,
{
    let tree = inputs.tree();
    let limit = match extent {
        NativeExtent::Own => usize::try_from(u32::from(tree.own_end()))
            .map_err(|_cause| OperatorFault::ShapeMismatch)?,
        NativeExtent::Whole => usize::from(tree.element_count()),
        NativeExtent::Filled => return Err(OperatorFault::WrongOperation),
    };
    project(
        buffers,
        inputs,
        resources,
        projection,
        file,
        (0..limit).map(|id| {
            u32::try_from(id)
                .map(Position::from)
                .map_err(|_overflow| OperatorFault::ShapeMismatch)
        }),
    )
}

/// Write projected rows in the position order selected by the full reader or by an index.
pub(crate) fn project<S>(
    buffers: &mut FileBuffers<S>,
    inputs: &impl PlanInputs<S>,
    resources: &mut impl Resources,
    projection: Projection<'_>,
    file: CellWord,
    positions: impl ExactSizeIterator<Item = Result<Position, OperatorFault>>,
) -> Result<S::Table, OperatorFault>
where
    S: Tables,
{
    project_with(
        buffers,
        inputs,
        resources,
        projection,
        ProjectOptions {
            file,
            used_columns: ALL_COLUMNS_MASK,
            retention: TableRetention::Temporary,
        },
        positions,
    )
}

/// Write projected rows, skipping text interning for unreferenced `Elements.text` columns when
/// `options.used_columns` proves those logical columns are never read by the consumer.
pub(crate) fn project_with<S>(
    buffers: &mut FileBuffers<S>,
    inputs: &impl PlanInputs<S>,
    resources: &mut impl Resources,
    projection: Projection<'_>,
    options: ProjectOptions,
    positions: impl ExactSizeIterator<Item = Result<Position, OperatorFault>>,
) -> Result<S::Table, OperatorFault>
where
    S: Tables,
{
    let ProjectOptions {
        file,
        used_columns,
        retention,
    } = options;
    let Projection {
        writer,
        shape,
        form,
        columns,
    } = projection;
    let width = usize::from(validate_projection(projection)?);
    let tree = inputs.tree();
    let mut out = crate::run::concepts::writers::service::temporary_writer(
        buffers,
        writer,
        shape,
        positions.len().into(),
    )?;
    let mut fields = std::iter::repeat_with(|| ryo_table::TableFill::take(&mut out))
        .take(width)
        .collect::<Vec<_>>();
    let written = positions.into_iter().try_for_each(|number| {
        let at = number?;
        if form == TreeForm::Edges && (u32::from(at) == 0 || tree.parent_of(at) == at) {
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
            let skip_text = form == TreeForm::Elements
                && u32::from(physical) == 2
                && ordinal < 64
                && (used_columns.0 & (1_u64 << ordinal)) == 0;
            let word = if skip_text {
                let kind = usize::from(u16::from(tree.kind_of(at)));
                if inputs.text_kinds().get(kind) == Some(&TextCarriage::Carries)
                    && matches!(tree.decoded_of(at), TokenText::AsWritten)
                {
                    let range = tree.span_of(at);
                    if span_in_bounds(range.start, range.end, resources.source())
                        == SpanValidity::Invalid
                    {
                        return Err(OperatorFault::InvalidSpan);
                    }
                }
                CellWord::from(0_u64)
            } else {
                native_word(buffers, inputs, resources, form, at, physical, file)?
            };
            field.push(word);
        }
        Ok(())
    });
    for mut field in fields {
        if written.is_err() {
            field.clear();
        }
        ryo_table::TableFill::column(&mut out, field);
    }
    let table = out.finish();
    if let Err(fault) = written {
        buffers.as_mut().store.release(table);
        return Err(fault);
    }
    if retention == TableRetention::Temporary {
        buffers.as_mut().temporaries.push(table.clone());
    }
    Ok(table)
}

/// Decode one requested physical column at a validated tree position. Reading token text can intern
/// a spelling, so callers retain the original position and requested-column order.
fn native_word<S>(
    buffers: &mut FileBuffers<S>,
    inputs: &impl PlanInputs<S>,
    resources: &mut impl Resources,
    form: TreeForm,
    at: Position,
    physical: ColumnNumber,
    file: CellWord,
) -> Result<CellWord, OperatorFault>
where
    S: Tables,
{
    let tree = inputs.tree();
    let span = || tree.span_of(at);
    let physical = u32::from(physical);
    Ok(match (form, physical) {
        (TreeForm::Elements | TreeForm::Places, 0) | (TreeForm::Edges, 1) => {
            u64::from(u32::from(at)).into()
        }
        (TreeForm::Elements, 1) => {
            let Some(&word) = inputs
                .kind_words()
                .get(usize::from(u16::from(tree.kind_of(at))))
            else {
                return Err(OperatorFault::Unbound);
            };
            word
        }
        (TreeForm::Elements, 2) => {
            let kind = usize::from(u16::from(tree.kind_of(at)));
            if inputs.text_kinds().get(kind) == Some(&TextCarriage::Carries) {
                match tree.decoded_of(at) {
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
                        buffers.as_mut().spelling.0.clear();
                        buffers.as_mut().spelling.0.extend_from_slice(bytes);
                        symbol(resources, buffers.as_ref().spelling.0.as_slice().into())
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
        (TreeForm::Edges, 0) => u64::from(u32::from(tree.parent_of(at))).into(),
        (TreeForm::Edges, 2) => u64::from(u32::from(tree.ordinal_of(at))).into(),
        (TreeForm::Edges, 3) => {
            let fields = match inputs.field_words() {
                FieldWords::Fixed(words) | FieldWords::File(words) => words,
            };
            fields
                .get(usize::from(u16::from(tree.field_of(at))))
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
            let place = location(&mut buffers.as_mut().lines, resources.source(), offset)?;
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
