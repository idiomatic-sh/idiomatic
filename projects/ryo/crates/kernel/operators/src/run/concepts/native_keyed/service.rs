//! Resolve native tree join keys against the driver's borrowed columns, then project matching tree rows in element order.
use super::schema::{
    BucketedReader, BucketedScan, JoinedColumn, MatchedPartner, NativePartner, Probe,
    ResolvedTreeSource, ResolvedWithBudget,
};
use crate::compare::types::{Comparator, Scalar};
use crate::kernels::concepts::select_plan::schema::{ALL_COLUMNS_MASK, ColumnMask};
use crate::operator_catalog::concepts::tokens::types::SourceOrdinal;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::{BoundSource, Producer, TreeForm};
use crate::run::concepts::resources::interface::Resources;
use crate::run::interface::PlanInputs;
use crate::run::types::{NativeExtent, RunPhase};
use ryo_table::{
    CellWord, ColumnNumber, ColumnRead as _, Position, StoredRead as _, TableColumns, Tables,
};
use ryo_tree::TreeRead as _;

/// Resolve one equality between the two sources, including projected native column order.
fn column(
    condition: &Scalar,
    partner: SourceOrdinal,
    projection: &[ColumnNumber],
) -> Option<JoinedColumn> {
    let Scalar::Compare(Comparator::Equal, left, right) = condition else {
        return None;
    };
    for (native, driver) in [
        (left.as_ref(), right.as_ref()),
        (right.as_ref(), left.as_ref()),
    ] {
        if let (Scalar::Column(owner, at, kind), Scalar::Column(other, from, other_kind)) =
            (native, driver)
            && *owner == partner
            && usize::from(*other) == 1 - usize::from(partner)
            && kind == other_kind
        {
            let physical = if projection.is_empty() {
                *at
            } else {
                let Ok(index) = usize::try_from(u32::from(*at)) else {
                    return None;
                };
                *projection.get(index)?
            };
            return Some(JoinedColumn {
                driver: *from,
                native: physical,
                kind: *kind,
            });
        }
    }
    None
}

/// Choose the highest-selectivity native probe across ALL top-level `Scalar::And` conjuncts.
pub(crate) fn lookup(
    form: TreeForm,
    condition: &Scalar,
    partner: SourceOrdinal,
    projection: &[ColumnNumber],
) -> Option<Probe> {
    use crate::operator_catalog::concepts::select_execution::service::{
        Fallibility, flatten_conjuncts, has_fallible,
    };
    use ryo_table::CellKind;
    if has_fallible(condition) == Fallibility::Fallible {
        return None;
    }
    let mut conjuncts = Vec::new();
    flatten_conjuncts(condition, &mut conjuncts);
    let mut element = None;
    let mut parent = None;
    let mut span = None;
    let mut file = None;
    for conjunct in conjuncts {
        let Some(key) = column(conjunct, partner, projection) else {
            continue;
        };
        match (form, u32::from(key.native), key.kind) {
            (TreeForm::Elements, 0, CellKind::Node) | (TreeForm::Edges, 1, CellKind::Node)
                if element.is_none() =>
            {
                element = Some(key.driver);
            }
            (TreeForm::Edges, 0, CellKind::Node) if parent.is_none() => {
                parent = Some(key.driver);
            }
            (TreeForm::Elements, 4, CellKind::Span) if span.is_none() => {
                span = Some(key.driver);
            }
            (TreeForm::Elements, 3, CellKind::File) if file.is_none() => {
                file = Some(key.driver);
            }
            _ => {}
        }
    }
    if let Some(driver) = element {
        return Some(Probe::Element(driver));
    }
    if let Some(span_driver) = span {
        return Some(Probe::Span {
            span: span_driver,
            file,
        });
    }
    parent.map(Probe::Parent)
}

/// Produce the union of matching right rows once. The standard select still consumes each left
/// occurrence, applies its predicate and projects in its normal order.
fn positions<S>(
    probe: &Probe,
    driver: &impl TableColumns,
    inputs: &impl PlanInputs<S>,
    file: CellWord,
    limit: ryo_table::Count,
) -> Result<Vec<Position>, OperatorFault>
where
    S: Tables,
{
    let tree = inputs.tree();
    let mut matched = rustc_hash::FxHashSet::default();
    let mut visited = rustc_hash::FxHashSet::default();
    let visible = |position: Position| {
        usize::try_from(u32::from(position))
            .is_ok_and(|ordinal| ordinal < usize::from(limit))
            .then_some(position)
    };
    let (key, file_column) = match *probe {
        Probe::Parent(column) | Probe::Element(column) => (column, None),
        Probe::Span {
            span,
            file: required,
        } => (span, required),
    };
    let keys = driver.column(key);
    let files = file_column.map(|column| driver.column(column));
    for row in crate::operator_catalog::concepts::columns::service::row_numbers(driver.rows())? {
        match *probe {
            Probe::Element(_) | Probe::Parent(_) => {
                let Ok(id) = u32::try_from(u64::from(keys.at(row))) else {
                    continue;
                };
                let Some(ordinal) = visible(id.into()) else {
                    continue;
                };
                if matches!(probe, Probe::Element(_)) {
                    let _inserted = matched.insert(ordinal);
                    continue;
                }
                if visited.insert(u64::from(id)) {
                    matched.extend(tree.child_rows(id.into()).filter_map(visible));
                }
            }
            Probe::Span { .. } => {
                if files.as_ref().is_some_and(|cursor| cursor.at(row) != file) {
                    continue;
                }
                let encoded = u64::from(keys.at(row));
                if !visited.insert(encoded) {
                    continue;
                }
                let start = u32::try_from(encoded >> 32_u32)
                    .map_err(|_overflow| OperatorFault::InvalidSpan)?;
                let end = u32::try_from(encoded & u64::from(u32::MAX))
                    .map_err(|_overflow| OperatorFault::InvalidSpan)?;
                matched.extend(tree.starting_at(start.into()).filter_map(|pos| {
                    visible(pos).filter(|_| u32::from(tree.span_of(pos).end) == end)
                }));
            }
        }
    }
    let mut ordered = matched.into_iter().collect::<Vec<_>>();
    ordered.sort_unstable();
    Ok(ordered)
}

/// Resolve either a direct `(BoundSource::Tree, Producer::Relation)` input or a single-hop
/// `OperatorCall::Base` node wrapping a per-file `Tree` input, including materialized row count.
fn resolve_tree_with_budget<'p, S>(
    program: &'p crate::prepare::types::PreparedProgram,
    buffers: &crate::run::types::FileBuffers<S>,
    node: &'p crate::prepare::types::BoundNode,
    ordinal: SourceOrdinal,
) -> Option<ResolvedWithBudget<'p>>
where
    S: Tables,
{
    let idx = usize::from(ordinal);
    match (node.sources.get(idx), node.producers.get(idx)) {
        (Some(BoundSource::Tree { form, columns, .. }), Some(Producer::Relation(relation))) => {
            Some(ResolvedWithBudget {
                source: ResolvedTreeSource {
                    relation: *relation,
                    form: *form,
                    columns,
                },
                materialized_rows: None,
            })
        }
        (Some(BoundSource::Node(base_id)), Some(Producer::Node(prod_id))) if base_id == prod_id => {
            let base_idx = crate::prepare::concepts::demands::service::plan_index(*base_id).0;
            if matches!(
                buffers.as_ref().constants.get(base_id),
                Some(
                    crate::run::types::NodeTable::Materialized(_)
                        | crate::run::types::NodeTable::Empty
                )
            ) {
                return None;
            }
            let slot_idx = usize::try_from(
                crate::run::concepts::inputs::service::frame_slot_of(
                    &buffers.as_ref().coloring,
                    &buffers.as_ref().protected,
                    *base_id,
                )
                .0,
            )
            .unwrap_or(usize::MAX);
            let materialized_rows = match buffers.as_ref().frame.get(slot_idx) {
                Some(entry) if entry.owner == *base_id => match &entry.value {
                    crate::run::types::NodeTable::Absent => None,
                    crate::run::types::NodeTable::Empty => return None,
                    crate::run::types::NodeTable::Materialized(handle) => {
                        Some(ryo_table::Count::from(usize::from(
                            buffers.as_ref().store.read(handle.as_ref()).rows(),
                        )))
                    }
                },
                _ => None,
            };
            let base_node = program.as_ref().nodes.get(base_idx)?;
            if !matches!(
                base_node.call,
                crate::operator_catalog::types::OperatorCall::Base(_)
            ) || base_node.fault.is_some()
                || base_node.lifetime != crate::prepare::types::StepScope::PerFile
            {
                return None;
            }
            let ([BoundSource::Tree { form, columns, .. }], [Producer::Relation(relation)]) =
                (base_node.sources.as_slice(), base_node.producers.as_slice())
            else {
                return None;
            };
            Some(ResolvedWithBudget {
                source: ResolvedTreeSource {
                    relation: *relation,
                    form: *form,
                    columns,
                },
                materialized_rows,
            })
        }
        _ => None,
    }
}

/// Resolve either a direct `(BoundSource::Tree, Producer::Relation)` input or a single-hop
/// `OperatorCall::Base` node wrapping a per-file `Tree` input.
/// Never bypasses a seeded cross-file constant or an already-empty `Base` node.
pub(crate) fn resolve_tree_source<'p, S>(
    program: &'p crate::prepare::types::PreparedProgram,
    buffers: &crate::run::types::FileBuffers<S>,
    node: &'p crate::prepare::types::BoundNode,
    ordinal: SourceOrdinal,
) -> Option<ResolvedTreeSource<'p>>
where
    S: Tables,
{
    resolve_tree_with_budget(program, buffers, node, ordinal).map(|found| found.source)
}

/// Compute the visible element limit for `extent`, or `None` for `NativeExtent::Filled`.
fn extent_limit<S, P>(
    inputs: &P,
    extent: NativeExtent,
) -> Result<Option<ryo_table::Count>, OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
{
    let tree = inputs.tree();
    match extent {
        NativeExtent::Own => usize::try_from(u32::from(tree.own_end()))
            .map(ryo_table::Count::from)
            .map(Some)
            .map_err(|_overflow| OperatorFault::ShapeMismatch),
        NativeExtent::Whole => Ok(Some(tree.element_count())),
        NativeExtent::Filled => Ok(None),
    }
}

/// Validate projection schema, grammar kind bounds, and cached text spans for a native tree source.
fn validate_projection_and_spans<'a, D, S, P, R>(
    run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
    shape: &'a ryo_table::Shape,
    source: ResolvedTreeSource<'a>,
    extent: NativeExtent,
) -> Result<crate::run::concepts::native_tables::schema::Projection<'a>, OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
    R: Resources,
{
    use crate::run::concepts::native_tables::schema::Projection;
    use crate::run::concepts::native_tables::service::{
        projection_projects, validate_projection, validate_tree_text_spans,
    };
    let projection = Projection {
        writer: crate::run::types::WriterSlot::Source,
        shape,
        form: source.form,
        columns: source.columns,
    };
    let _width = validate_projection(projection)?;
    let tree = run.inputs.tree();
    if source.form == TreeForm::Elements
        && projection_projects(projection, 1.into()) == ryo_tree::Presence::Present
        && ryo_tree::tree_read::service::kinds(tree.kinds_present())
            .any(|code| usize::from(u16::from(code)) >= run.inputs.kind_words().len())
    {
        return Err(OperatorFault::Unbound);
    }
    if source.form == TreeForm::Elements
        && projection_projects(projection, 2.into()) == ryo_tree::Presence::Present
    {
        validate_tree_text_spans(run.buffers, run.inputs, run.resources, extent)?;
    }
    Ok(projection)
}

/// Validate projection, grammar kinds, and text spans for an unmaterialized native tree input
/// (used before short-circuiting a restricted join on empty left keys).
pub(crate) fn validate_tree_input<D, S, P, R>(
    run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
    node: &crate::prepare::types::BoundNode,
    ordinal: SourceOrdinal,
) -> Result<(), OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
    R: Resources,
{
    let Some(resolved) = resolve_tree_with_budget(run.program, run.buffers, node, ordinal) else {
        return Ok(());
    };
    let extent = run.inputs.native_extent(resolved.source.relation);
    if !matches!(extent, NativeExtent::Own | NativeExtent::Whole) {
        return Ok(());
    }
    let Some(shape) = node.source_shapes.get(usize::from(ordinal)) else {
        return Err(OperatorFault::ShapeMismatch);
    };
    let _projection = validate_projection_and_spans(run, shape, resolved.source, extent)?;
    Ok(())
}

/// Decline any source, phase or key shape without a matching native query; the caller reads its usual table.
pub(crate) fn partner<'t, D, S, P, R>(
    run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
    condition: &Scalar,
    used_columns: ColumnMask,
    partner: SourceOrdinal,
    driving: &impl TableColumns,
    slot: &'t std::cell::OnceCell<S::Table>,
) -> Result<NativePartner<'t, S>, OperatorFault>
where
    S: Tables + 't,
    P: PlanInputs<S>,
    R: Resources,
{
    let Some(node) = run
        .program
        .as_ref()
        .nodes
        .get(usize::try_from(u32::from(run.node)).map_err(|_overflow| OperatorFault::NotRun)?)
    else {
        return Err(OperatorFault::NotRun);
    };
    partner_for_node(run, node, condition, partner, driving, used_columns, slot)
}

/// Whether `partner` of `node` can be resolved directly from the file's native syntax tree without
/// pulling its upstream `Base` node.
pub(crate) fn can_probe_partner<D, S, P, R>(
    run: &crate::kernels::types::Evaluation<'_, D, S, P, R>,
    node: &crate::prepare::types::BoundNode,
    condition: &Scalar,
    partner: SourceOrdinal,
) -> ryo_tree::Presence
where
    S: Tables,
    P: PlanInputs<S>,
{
    if !matches!(run.inputs.phase(), RunPhase::File(_)) {
        return ryo_tree::Presence::Absent;
    }
    let Some(resolved) = resolve_tree_with_budget(run.program, run.buffers, node, partner) else {
        return ryo_tree::Presence::Absent;
    };
    if resolved.materialized_rows.is_some() {
        return ryo_tree::Presence::Absent;
    }
    if matches!(
        run.inputs.native_extent(resolved.source.relation),
        NativeExtent::Own | NativeExtent::Whole
    ) && lookup(
        resolved.source.form,
        condition,
        partner,
        resolved.source.columns,
    )
    .is_some()
    {
        ryo_tree::Presence::Present
    } else {
        ryo_tree::Presence::Absent
    }
}

/// Validate projection/grammar/spans and materialize `matched` partner positions into `slot`.
fn finish_partner_positions<'t, D, S, P, R>(
    run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
    found: MatchedPartner<'_>,
    slot: &'t std::cell::OnceCell<S::Table>,
) -> Result<NativePartner<'t, S>, OperatorFault>
where
    S: Tables + 't,
    P: PlanInputs<S>,
    R: Resources,
{
    use crate::run::concepts::native_tables::schema::{ProjectOptions, TableRetention};
    use crate::run::concepts::native_tables::service::project_with;
    let MatchedPartner {
        node,
        source,
        extent,
        file,
        partner,
        used_columns,
        matched,
    } = found;
    let Some(shape) = node.source_shapes.get(usize::from(partner)) else {
        return Err(OperatorFault::ShapeMismatch);
    };
    let projection = validate_projection_and_spans(run, shape, source, extent)?;
    if matched.is_empty() {
        return Ok(NativePartner::Empty);
    }
    let result = project_with(
        run.buffers,
        run.inputs,
        run.resources,
        projection,
        ProjectOptions {
            file,
            used_columns,
            retention: TableRetention::Temporary,
        },
        matched.into_iter().map(Ok),
    )?;
    let reader = crate::run::concepts::inputs::service::read_held(
        &run.buffers.as_ref().store,
        slot,
        result,
    )?;
    crate::run::concepts::inputs::service::count_input(&mut run.rows_in, reader.rows());
    Ok(NativePartner::Matched(reader))
}

/// Probe a native tree partner driven by an owned `S::Table`, avoiding overlapping borrows of
/// `run.buffers` while reading driving keys.
pub(crate) fn partner_for_table<'t, D, S, P, R>(
    run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
    node: &crate::prepare::types::BoundNode,
    condition: &Scalar,
    partner: SourceOrdinal,
    driving_table: &S::Table,
    used_columns: ColumnMask,
    slot: &'t std::cell::OnceCell<S::Table>,
) -> Result<NativePartner<'t, S>, OperatorFault>
where
    S: Tables + 't,
    P: PlanInputs<S>,
    R: Resources,
{
    let RunPhase::File(file) = run.inputs.phase() else {
        return Ok(NativePartner::Declined);
    };
    let Some(resolved) = resolve_tree_with_budget(run.program, run.buffers, node, partner) else {
        return Ok(NativePartner::Declined);
    };
    let Some(key) = lookup(
        resolved.source.form,
        condition,
        partner,
        resolved.source.columns,
    ) else {
        return Ok(NativePartner::Declined);
    };
    let extent = run.inputs.native_extent(resolved.source.relation);
    let Some(limit) = extent_limit(run.inputs, extent)? else {
        return Ok(NativePartner::Declined);
    };
    let matched = {
        let driving = run.buffers.as_ref().store.read(driving_table);
        if resolved
            .materialized_rows
            .is_some_and(|rows| usize::from(driving.rows()).saturating_mul(4) >= usize::from(rows))
        {
            return Ok(NativePartner::Declined);
        }
        positions(&key, &driving, run.inputs, file, limit)?
    };
    finish_partner_positions(
        run,
        MatchedPartner {
            node,
            source: resolved.source,
            extent,
            file,
            partner,
            used_columns,
            matched,
        },
        slot,
    )
}

/// Probe a native tree partner for an explicit bound `node`, lazily projecting `.text` only for
/// matched positions after per-file cached span validation.
pub(crate) fn partner_for_node<'t, D, S, P, R>(
    run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
    node: &crate::prepare::types::BoundNode,
    condition: &Scalar,
    partner: SourceOrdinal,
    driving: &impl TableColumns,
    used_columns: ColumnMask,
    slot: &'t std::cell::OnceCell<S::Table>,
) -> Result<NativePartner<'t, S>, OperatorFault>
where
    S: Tables + 't,
    P: PlanInputs<S>,
    R: Resources,
{
    let RunPhase::File(file) = run.inputs.phase() else {
        return Ok(NativePartner::Declined);
    };
    let Some(resolved) = resolve_tree_with_budget(run.program, run.buffers, node, partner) else {
        return Ok(NativePartner::Declined);
    };
    if resolved
        .materialized_rows
        .is_some_and(|rows| usize::from(driving.rows()).saturating_mul(4) >= usize::from(rows))
    {
        return Ok(NativePartner::Declined);
    }
    let Some(key) = lookup(
        resolved.source.form,
        condition,
        partner,
        resolved.source.columns,
    ) else {
        return Ok(NativePartner::Declined);
    };
    let extent = run.inputs.native_extent(resolved.source.relation);
    let Some(limit) = extent_limit(run.inputs, extent)? else {
        return Ok(NativePartner::Declined);
    };
    let matched = positions(&key, driving, run.inputs, file, limit)?;
    finish_partner_positions(
        run,
        MatchedPartner {
            node,
            source: resolved.source,
            extent,
            file,
            partner,
            used_columns,
            matched,
        },
        slot,
    )
}

/// Collect sorted unique native tree positions matching `keys` under `probe_kind`.
fn collect_key_positions<S, P>(
    probe_kind: &Probe,
    keys: &S::DistinctKeys,
    inputs: &P,
    limit: ryo_table::Count,
) -> Result<Vec<Position>, OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
{
    let tree = inputs.tree();
    let visible = |position: Position| {
        usize::try_from(u32::from(position))
            .is_ok_and(|ordinal| ordinal < usize::from(limit))
            .then_some(position)
    };
    let mut matched = Vec::new();
    for key in keys.clone() {
        let raw = u64::from(key);
        if raw == u64::MAX {
            continue;
        }
        match probe_kind {
            Probe::Element(_) => {
                if let Ok(id) = u32::try_from(raw)
                    && let Some(pos) = visible(id.into())
                {
                    matched.push(pos);
                }
            }
            Probe::Parent(_) => {
                if let Ok(id) = u32::try_from(raw)
                    && visible(id.into()).is_some()
                {
                    matched.extend(tree.child_rows(id.into()).filter_map(visible));
                }
            }
            Probe::Span { .. } => {
                let start =
                    u32::try_from(raw >> 32_u32).map_err(|_overflow| OperatorFault::InvalidSpan)?;
                let end = u32::try_from(raw & u64::from(u32::MAX))
                    .map_err(|_overflow| OperatorFault::InvalidSpan)?;
                matched.extend(tree.starting_at(start.into()).filter_map(|pos| {
                    visible(pos).filter(|_| u32::from(tree.span_of(pos).end) == end)
                }));
            }
        }
    }
    matched.sort_unstable();
    matched.dedup();
    Ok(matched)
}

/// Gather matching native tree rows for `keys` on `(target_node, keyed_ord, keyed_col)` without
/// materializing an upstream `Base(Tree)` node. Returns an owned table (`TableRetention::Owned`).
pub(crate) fn gather_tree_keys<D, S, P, R>(
    run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
    target_node: &crate::prepare::types::BoundNode,
    keyed_ord: SourceOrdinal,
    keyed_col: ColumnNumber,
    keys: &S::DistinctKeys,
) -> Result<Option<S::Table>, OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
    R: Resources,
{
    use crate::run::concepts::native_tables::schema::{ProjectOptions, TableRetention};
    use crate::run::concepts::native_tables::service::project_with;
    use ryo_table::CellKind;
    let RunPhase::File(file) = run.inputs.phase() else {
        return Ok(None);
    };
    let Some(resolved) = resolve_tree_with_budget(run.program, run.buffers, target_node, keyed_ord)
    else {
        return Ok(None);
    };
    if resolved.materialized_rows.is_some() {
        return Ok(None);
    }
    let ResolvedTreeSource {
        relation,
        form,
        columns,
    } = resolved.source;
    let extent = run.inputs.native_extent(relation);
    let Some(limit) = extent_limit(run.inputs, extent)? else {
        return Ok(None);
    };
    if usize::from(limit) > 0 && keys.len().saturating_mul(4) >= usize::from(limit) {
        return Ok(None);
    }
    let Some(shape) = target_node.source_shapes.get(usize::from(keyed_ord)) else {
        return Err(OperatorFault::MissingInput);
    };
    let Ok(col_idx) = usize::try_from(u32::from(keyed_col)) else {
        return Ok(None);
    };
    let Some(col_decl) = ryo_table::table::service::columns(shape).get(col_idx) else {
        return Ok(None);
    };
    let physical = if columns.is_empty() {
        keyed_col
    } else if let Some(&phys) = columns.get(col_idx) {
        phys
    } else {
        return Ok(None);
    };
    let probe_kind = match (form, u32::from(physical), col_decl.kind) {
        (TreeForm::Elements, 0, CellKind::Node) | (TreeForm::Edges, 1, CellKind::Node) => {
            Probe::Element(keyed_col)
        }
        (TreeForm::Edges, 0, CellKind::Node) => Probe::Parent(keyed_col),
        (TreeForm::Elements, 4, CellKind::Span) => Probe::Span {
            span: keyed_col,
            file: None,
        },
        _ => return Ok(None),
    };
    let projection = validate_projection_and_spans(run, shape, resolved.source, extent)?;
    let matched = collect_key_positions(&probe_kind, keys, run.inputs, limit)?;
    let table = project_with(
        run.buffers,
        run.inputs,
        run.resources,
        projection,
        ProjectOptions {
            file,
            used_columns: ALL_COLUMNS_MASK,
            retention: TableRetention::Owned,
        },
        matched.into_iter().map(Ok),
    )?;
    Ok(Some(table))
}

/// Read a single select source directly via native `ids_of_kind`/`ids_of_field` buckets when eligible.
pub(crate) fn select_bucket<'t, D, S, P, R>(
    run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
    ordinal: SourceOrdinal,
    condition: &Scalar,
    used_columns: ColumnMask,
    slot: &'t std::cell::OnceCell<S::Table>,
) -> Result<BucketedScan<'t, S>, OperatorFault>
where
    S: Tables + 't,
    P: PlanInputs<S>,
    R: Resources,
{
    use crate::run::concepts::native_tables::schema::{
        BucketMaterialize, BucketScan, BucketedTable, Projection,
    };
    let Some(node) = run
        .program
        .as_ref()
        .nodes
        .get(crate::prepare::concepts::demands::service::plan_index(run.node).0)
    else {
        return Err(OperatorFault::NotRun);
    };
    let RunPhase::File(file) = run.inputs.phase() else {
        return Ok(BucketedScan::Declined);
    };
    let Some(resolved) = resolve_tree_with_budget(run.program, run.buffers, node, ordinal) else {
        return Ok(BucketedScan::Declined);
    };
    let extent = run.inputs.native_extent(resolved.source.relation);
    if !matches!(extent, NativeExtent::Own | NativeExtent::Whole) {
        return Ok(BucketedScan::Declined);
    }
    let Some(shape) = node.source_shapes.get(usize::from(ordinal)) else {
        return Err(OperatorFault::ShapeMismatch);
    };
    let max_bucket_rows = resolved
        .materialized_rows
        .map(|rows| ryo_table::Count::from(usize::from(rows) / 4));
    let BucketedTable { table, column } =
        match crate::run::concepts::native_tables::service::materialize_bucket(
            run.buffers,
            run.inputs,
            run.resources,
            BucketScan {
                projection: Projection {
                    writer: crate::run::types::WriterSlot::Source,
                    shape,
                    form: resolved.source.form,
                    columns: resolved.source.columns,
                },
                extent,
                file,
                source_ordinal: ordinal,
                condition,
                max_bucket_rows,
                used_columns,
            },
        )? {
            BucketMaterialize::Matched(bucketed) => bucketed,
            BucketMaterialize::Empty => return Ok(BucketedScan::Empty),
            BucketMaterialize::Declined => return Ok(BucketedScan::Declined),
        };
    let reader =
        crate::run::concepts::inputs::service::read_held(&run.buffers.as_ref().store, slot, table)?;
    crate::run::concepts::inputs::service::count_input(&mut run.rows_in, reader.rows());
    Ok(BucketedScan::Matched(BucketedReader { reader, column }))
}
