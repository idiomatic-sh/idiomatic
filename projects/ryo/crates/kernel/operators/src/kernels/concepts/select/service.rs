//! Recognize seeded closure joins and project discovered destinations without invoking collaborators.
use crate::operator_catalog::collections::operators::closure::item::EdgeArguments;
use crate::operator_catalog::collections::operators::select::types::{
    ProjectedColumn, SelectArguments, Selection,
};
use crate::operator_catalog::concepts::arguments::types::EdgeKeys;
use crate::operator_catalog::concepts::select_execution::service::{
    SeedProjection, projected_column, seed_key, seed_projection, seed_residual, seed_terms,
};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall as Call;
use crate::prepare::concepts::steps::types::PlanNodeId;
use crate::prepare::types::{BoundNode, PreparedProgram};
use crate::run::types::{FileBuffers, NodeRows};
use ryo_table::{ColumnRead as _, Shape, Tables};

/// Eligible single-consumer closure paired with its seed projection.
pub(crate) struct SeededTarget<'a> {
    /// Plan node of the unmaterialized closure producer.
    pub closure_id: PlanNodeId,
    /// Closure edge arguments.
    pub closure: &'a EdgeArguments,
    /// Schema of the closure's edge input.
    pub edge_shape: &'a Shape,
    /// Verified direct column projection for the seeded traversal.
    pub projection: SeedProjection<'a>,
}

/// Check whether a select over a single-consumer closure can be evaluated by seeded reachability.
pub(crate) fn seeded_target<'a, S>(
    program: &'a PreparedProgram,
    buffers: &FileBuffers<S>,
    node: &'a BoundNode,
    select: &'a Selection,
    arguments: &SelectArguments,
) -> Option<SeededTarget<'a>>
where
    S: Tables,
{
    let projection = seed_projection(select, arguments)?;
    let [_, crate::prepare::types::Producer::Node(closure_id)] = node.producers.as_slice() else {
        return None;
    };
    let closure_node = program
        .as_ref()
        .nodes
        .get(crate::prepare::concepts::demands::service::plan_index(*closure_id).0)?;
    if closure_node.consumers != crate::prepare::types::Consumers::Single
        || buffers
            .as_ref()
            .protected
            .get(crate::prepare::concepts::demands::service::plan_index(*closure_id).0)
            == Some(&crate::run::types::Retention::Complete)
        || !matches!(
            crate::run::service::rows(buffers, *closure_id),
            NodeRows::Absent
        )
        || closure_node.fault.is_some()
    {
        return None;
    }
    let Call::Closure(closure) = &closure_node.call else {
        return None;
    };
    let unpartitioned = match &closure.keys {
        EdgeKeys::Unwritten => true,
        EdgeKeys::Written(keys) => keys.is_empty(),
    };
    if !unpartitioned {
        return None;
    }
    let [edge_shape] = closure_node.source_shapes.as_slice() else {
        return None;
    };
    Some(SeededTarget {
        closure_id: *closure_id,
        closure,
        edge_shape,
        projection,
    })
}

/// Read from the current driver row or the closure endpoints already in the traversal.
enum ProjectedValue<C> {
    /// Borrowed once for the output column.
    Driver(C),
    /// The requested closure root.
    Origin,
    /// An endpoint discovered by the traversal.
    Destination,
}

/// Open the one driver cursor, or identify an endpoint provided directly by traversal.
fn bind_column<D>(driver: &D, term: ProjectedColumn) -> ProjectedValue<D::Cursor<'_>>
where
    D: ryo_table::TableColumns,
{
    if usize::from(term.source) == 0 {
        ProjectedValue::Driver(driver.column(term.column))
    } else if u32::from(term.column) == 0 {
        ProjectedValue::Origin
    } else {
        ProjectedValue::Destination
    }
}

/// Project each discovered destination immediately while the driving row and edge reader are lent.
pub(crate) fn seeded_closure<S>(
    projection: &SeedProjection<'_>,
    driver: &impl ryo_table::TableColumns,
    columns: &crate::kernels::concepts::partitions::schema::GraphColumns<
        impl ryo_table::ColumnRead,
    >,
    scratch: &mut crate::kernels::schema::GraphScratch,
    store: &mut S,
    mut writer: S::Writer,
) -> Result<S::Table, OperatorFault>
where
    S: Tables,
{
    use ryo_table::{TableFill as _, TableWrite as _};
    let mut fields = seed_terms(projection)
        .iter()
        .filter_map(projected_column)
        .map(|term| (writer.take(), bind_column(driver, term)))
        .collect::<Vec<_>>();
    let keys = driver.column(seed_key(projection));
    let residuals = seed_residual(projection).map(|column| driver.column(column));
    let walked = (|| {
        for number in
            crate::operator_catalog::concepts::columns::service::row_numbers(driver.rows())?
        {
            let origin = keys.at(number);
            if u64::from(origin) == u64::MAX {
                continue;
            }
            let residual = residuals.as_ref().map(|cursor| cursor.at(number));
            crate::kernels::concepts::traversal::service::reachable_from(
                scratch,
                columns,
                &[],
                origin,
                |reached| {
                    if residual.is_some_and(|key| key != reached || u64::from(key) == u64::MAX) {
                        return;
                    }
                    if fields.is_empty() {
                        writer.row(&[]);
                    }
                    for (field, source) in &mut fields {
                        let word = match source {
                            ProjectedValue::Driver(cursor) => cursor.at(number),
                            ProjectedValue::Origin => origin,
                            ProjectedValue::Destination => reached,
                        };
                        field.push(word);
                    }
                },
            )
            .map_err(crate::kernels::concepts::traversal::service::graph_fault)?;
        }
        Ok(())
    })();
    for (field, _) in fields {
        ryo_table::TableFill::column(&mut writer, field);
    }
    let table = writer.finish();
    match walked {
        Ok(()) => Ok(table),
        Err(fault) => {
            store.release(table);
            Err(fault)
        }
    }
}

/// Open deduplication cursors when a single-source select removes columns.
pub(crate) fn distinct_columns<'a, S>(
    select: &Selection,
    inputs: &'a [S],
    file_domain: crate::operator_catalog::concepts::arguments::types::FileDomain,
) -> Result<Option<Vec<<S as ryo_table::TableColumns>::Cursor<'a>>>, OperatorFault>
where
    S: ryo_table::TableRead,
{
    match select.multiplicity {
        crate::operator_catalog::collections::operators::select::types::Multiplicity::Distinct => {
            let [source] = inputs else {
                return Err(OperatorFault::ShapeMismatch);
            };
            let has_non_file = file_domain
                == crate::operator_catalog::concepts::arguments::types::FileDomain::SingleFileClean
                && select.values.iter().any(|expr| {
                    matches!(
                        expr,
                        crate::compare::types::Scalar::Column(_, _, kind)
                            if *kind != ryo_table::CellKind::File
                    )
                });
            let mut cursors = Vec::with_capacity(select.values.len());
            for expr in &select.values {
                match expr {
                    crate::compare::types::Scalar::Column(_, column, kind) => {
                        if has_non_file && *kind == ryo_table::CellKind::File {
                            continue;
                        }
                        cursors.push(source.column(*column));
                    }
                    crate::compare::types::Scalar::Value(..)
                    | crate::compare::types::Scalar::Compare(..)
                    | crate::compare::types::Scalar::And(..)
                    | crate::compare::types::Scalar::Or(..)
                    | crate::compare::types::Scalar::Not(_)
                    | crate::compare::types::Scalar::Member(..)
                    | crate::compare::types::Scalar::MemberSet(..)
                    | crate::compare::types::Scalar::Test(..)
                    | crate::compare::types::Scalar::RejectedPattern(..)
                    | crate::compare::types::Scalar::Call(..) => {
                        return Err(OperatorFault::ShapeMismatch);
                    }
                }
            }
            Ok(Some(cursors))
        }
        crate::operator_catalog::collections::operators::select::types::Multiplicity::All => {
            Ok(None)
        }
    }
}

/// Index closure edges for a seeded traversal target.
pub(crate) fn index_seeded<'a, S>(
    graph: &mut crate::kernels::schema::GraphScratch,
    target: &SeededTarget<'_>,
    edges: &'a S::Reader<'a>,
) -> Result<
    crate::kernels::concepts::partitions::schema::GraphColumns<
        <S::Reader<'a> as ryo_table::TableColumns>::Cursor<'a>,
    >,
    OperatorFault,
>
where
    S: Tables,
{
    crate::kernels::concepts::traversal::service::index_reachable(
        graph,
        crate::kernels::schema::Endpoints {
            start: &target.closure.source,
            end: &target.closure.destination,
        },
        &[],
        edges,
        target.edge_shape,
    )
    .map_err(crate::kernels::concepts::traversal::service::graph_fault)
}

/// Complete a seeded closure projection once adjacency indexing has succeeded.
pub(crate) fn finish_seeded_table<D, S, P, R>(
    run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
    target: &SeededTarget<'_>,
    driving: &S::Reader<'_>,
    destination: &crate::kernels::concepts::partitions::schema::GraphColumns<
        impl ryo_table::ColumnRead,
    >,
) -> Result<(), OperatorFault>
where
    S: Tables,
{
    let out = crate::run::concepts::writers::service::writer(
        run.buffers,
        run.node,
        ryo_table::StoredRead::rows(driving),
    )?;
    let state = run.buffers.as_mut();
    let table = seeded_closure(
        &target.projection,
        driving,
        destination,
        &mut state.graph,
        &mut state.store,
        out,
    )?;
    crate::run::service::publish(run, table);
    Ok(())
}

/// Choose the partner source ordinal (0 or 1) for a two-source select.
pub(crate) fn partner_ordinal(
    probe: &crate::operator_catalog::concepts::arguments::types::ProbeMark,
) -> crate::operator_catalog::concepts::tokens::types::SourceOrdinal {
    match probe {
        crate::operator_catalog::concepts::arguments::types::ProbeMark::Probed(id)
            if usize::from(*id) < 2 =>
        {
            *id
        }
        crate::operator_catalog::concepts::arguments::types::ProbeMark::Unmarked
        | crate::operator_catalog::concepts::arguments::types::ProbeMark::Filtered(_)
        | crate::operator_catalog::concepts::arguments::types::ProbeMark::Probed(_) => 1.into(),
    }
}

/// Whether a join producer reads directly from a raw unfiltered native syntax tree.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TreeProducer {
    /// Producer is a direct `Tree` or `Base(Tree)` scan.
    RawTree,
    /// Producer is another operator or non-tree relation.
    Other,
}

/// Whether a join producer is an unfiltered, not-yet-filled provider relation.
#[derive(Clone, Copy, PartialEq, Eq)]
enum UnfilledRelation {
    /// Producer reads an unfiltered non-tree relation not yet present in `buffers.fills`.
    Unfilled,
    /// Producer is already filled, is a native tree, or is a filtered derived step.
    Other,
}

/// Whether a join condition restricts a single source with an indexable bucket filter.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BucketFilter {
    /// Condition carries a single-source indexable literal or member filter.
    Present,
    /// No single-source indexable bucket filter applies to this source.
    Absent,
}

/// Static profile of producer `ordinal` on `node`.
fn producer_profile(
    program: &PreparedProgram,
    node: &BoundNode,
    ordinal: crate::operator_catalog::concepts::tokens::types::SourceOrdinal,
) -> crate::prepare::types::NodeProfile {
    use crate::operator_catalog::concepts::arguments::types::FileDomain;
    use crate::prepare::types::{FaultRisk, NodeProfile, Producer, ScanSelectivity, TraversalCost};
    match node.producers.get(usize::from(ordinal)) {
        Some(Producer::Node(id)) => program
            .as_ref()
            .nodes
            .get(crate::prepare::concepts::demands::service::plan_index(*id).0)
            .map_or(
                NodeProfile {
                    heavy_traversal: TraversalCost::Light,
                    unfiltered_scan: ScanSelectivity::Selective,
                    subgraph_may_fault: FaultRisk::MayFault,
                    file_domain: FileDomain::General,
                },
                |up| up.profile,
            ),
        Some(Producer::Relation(_)) => NodeProfile {
            heavy_traversal: TraversalCost::Light,
            unfiltered_scan: ScanSelectivity::Unfiltered,
            subgraph_may_fault: FaultRisk::Clean,
            file_domain: FileDomain::General,
        },
        Some(Producer::Hosted(_)) => NodeProfile {
            heavy_traversal: TraversalCost::Light,
            unfiltered_scan: ScanSelectivity::Selective,
            subgraph_may_fault: FaultRisk::MayFault,
            file_domain: FileDomain::General,
        },
        _ => NodeProfile::default(),
    }
}

/// Whether producer `ordinal` of `node` is a raw unfiltered native tree or `Base(Tree)`.
fn is_tree_producer(
    program: &PreparedProgram,
    node: &BoundNode,
    ordinal: crate::operator_catalog::concepts::tokens::types::SourceOrdinal,
) -> TreeProducer {
    use crate::prepare::types::{BoundSource, Producer};
    let idx = usize::from(ordinal);
    let raw = match (node.sources.get(idx), node.producers.get(idx)) {
        (Some(BoundSource::Tree { .. }), Some(Producer::Relation(_))) => true,
        (Some(BoundSource::Node(up_id)), Some(Producer::Node(prod_id))) if up_id == prod_id => {
            program
                .as_ref()
                .nodes
                .get(crate::prepare::concepts::demands::service::plan_index(*up_id).0)
                .is_some_and(|up| {
                    matches!(up.call, Call::Base(_))
                        && matches!(up.sources.as_slice(), [BoundSource::Tree { .. }])
                })
        }
        _ => false,
    };
    if raw {
        TreeProducer::RawTree
    } else {
        TreeProducer::Other
    }
}

/// Check whether `condition` contains a single-source indexable literal/member constraint on `ordinal`.
fn has_bucket_filter(
    condition: &crate::compare::types::Scalar,
    ordinal: crate::operator_catalog::concepts::tokens::types::SourceOrdinal,
) -> BucketFilter {
    use crate::operator_catalog::concepts::select_execution::service::{
        flatten_conjuncts, single_source_candidate,
    };
    let mut conjuncts = Vec::new();
    flatten_conjuncts(condition, &mut conjuncts);
    if conjuncts
        .into_iter()
        .any(|conj| single_source_candidate(conj, ordinal).is_some())
    {
        BucketFilter::Present
    } else {
        BucketFilter::Absent
    }
}

/// Whether producer `ordinal` of `node` is an unfiltered, not-yet-filled non-tree relation.
fn unfilled_relation_producer<S>(
    program: &PreparedProgram,
    node: &BoundNode,
    buffers: &FileBuffers<S>,
    ordinal: crate::operator_catalog::concepts::tokens::types::SourceOrdinal,
) -> UnfilledRelation
where
    S: Tables,
{
    use crate::prepare::types::{BoundSource, Producer};
    let idx = usize::from(ordinal);
    let relation = match (node.sources.get(idx), node.producers.get(idx)) {
        (Some(BoundSource::Tree { .. }), _) => None,
        (_, Some(Producer::Relation(id))) => Some(*id),
        (Some(BoundSource::Node(up_id)), Some(Producer::Node(prod_id))) if up_id == prod_id => {
            program
                .as_ref()
                .nodes
                .get(crate::prepare::concepts::demands::service::plan_index(*up_id).0)
                .and_then(|up| {
                    if matches!(up.call, Call::Base(_))
                        && !matches!(up.sources.as_slice(), [BoundSource::Tree { .. }])
                        && let [Producer::Relation(id)] = up.producers.as_slice()
                    {
                        Some(*id)
                    } else {
                        None
                    }
                })
        }
        _ => None,
    };
    if relation.is_some_and(|id| !buffers.as_ref().fills.contains(&id)) {
        UnfilledRelation::Unfilled
    } else {
        UnfilledRelation::Other
    }
}

/// Choose the partner (second-evaluated) ordinal for a two-source `Select`, swapping evaluation
/// order only when one side strictly dominates the other for short-circuiting or keyed probing:
/// 1. Unfiltered raw native tree on default-first side vs a selective non-heavy partner;
/// 2. Unfiltered not-yet-filled provider relation on default-first side vs a selective non-heavy partner;
/// 3. Heavy graph/axis traversal on default-first side vs a non-heavy, non-unfiltered partner.
pub(crate) fn choose_pair_partner<S>(
    program: &PreparedProgram,
    node: &BoundNode,
    buffers: &FileBuffers<S>,
    condition: &crate::compare::types::Scalar,
    probe: &crate::operator_catalog::concepts::arguments::types::ProbeMark,
) -> crate::operator_catalog::concepts::tokens::types::SourceOrdinal
where
    S: Tables,
{
    use crate::prepare::types::{FaultRisk, ScanSelectivity, TraversalCost};
    let default_partner = partner_ordinal(probe);
    let default_first = kept_ordinal(default_partner);
    let p_first = producer_profile(program, node, default_first);
    let p_second = producer_profile(program, node, default_partner);
    if p_first.subgraph_may_fault == FaultRisk::MayFault
        || p_second.subgraph_may_fault == FaultRisk::MayFault
    {
        return default_partner;
    }
    let first_raw_tree = is_tree_producer(program, node, default_first) == TreeProducer::RawTree
        && has_bucket_filter(condition, default_first) == BucketFilter::Absent;
    let first_unfilled_rel = unfilled_relation_producer(program, node, buffers, default_first)
        == UnfilledRelation::Unfilled;
    let second_is_selective = p_second.heavy_traversal == TraversalCost::Light
        && (p_second.unfiltered_scan == ScanSelectivity::Selective
            || (is_tree_producer(program, node, default_partner) == TreeProducer::RawTree
                && has_bucket_filter(condition, default_partner) == BucketFilter::Present));
    if (p_first.heavy_traversal == TraversalCost::Heavy || first_raw_tree || first_unfilled_rel)
        && second_is_selective
    {
        default_first
    } else {
        default_partner
    }
}

/// Choose which input ordinal (`0` or `1`) to evaluate first for `AsOf` / `OrderedMatch`.
pub(crate) fn choose_paired_first<S>(
    program: &PreparedProgram,
    node: &BoundNode,
    buffers: &FileBuffers<S>,
) -> crate::operator_catalog::concepts::tokens::types::SourceOrdinal
where
    S: Tables,
{
    use crate::prepare::types::{FaultRisk, ScanSelectivity, TraversalCost};
    let p0 = producer_profile(program, node, 0.into());
    let p1 = producer_profile(program, node, 1.into());
    if p0.subgraph_may_fault == FaultRisk::MayFault || p1.subgraph_may_fault == FaultRisk::MayFault
    {
        return 0.into();
    }
    let first_unfilled_rel =
        unfilled_relation_producer(program, node, buffers, 0.into()) == UnfilledRelation::Unfilled;
    if (p0.heavy_traversal == TraversalCost::Heavy || first_unfilled_rel)
        && p1.heavy_traversal == TraversalCost::Light
        && p1.unfiltered_scan == ScanSelectivity::Selective
    {
        1.into()
    } else {
        0.into()
    }
}

/// Check whether the current single-source candidate row has already been emitted.
pub(crate) fn is_repeated<C>(
    unique: Option<&[C]>,
    current: &[ryo_table::RowNumber],
    seen: &mut crate::run::concepts::row_groups::schema::DistinctRows,
) -> Result<crate::run::concepts::row_groups::schema::Occurrence, OperatorFault>
where
    C: ryo_table::ColumnRead,
{
    let Some(keys) = unique else {
        return Ok(crate::run::concepts::row_groups::schema::Occurrence::First);
    };
    let [one] = current else {
        return Err(OperatorFault::ShapeMismatch);
    };
    Ok(crate::run::concepts::resources::service::first(
        seen, keys, *one,
    ))
}

/// Collect all distinct column references across `shapes` for `SelectedColumns::All`.
pub(crate) fn all_selected_columns(
    shapes: &[&Shape],
) -> Result<Vec<crate::compare::types::Scalar>, OperatorFault> {
    let mut names = rustc_hash::FxHashSet::default();
    let mut fields = Vec::new();
    for (source, shape) in shapes.iter().enumerate() {
        for (idx, col) in ryo_table::table::service::columns(shape).iter().enumerate() {
            if names.insert(&col.name) {
                let ordinal = u32::try_from(idx).map_err(|_err| OperatorFault::ShapeMismatch)?;
                fields.push(crate::compare::types::Scalar::Column(
                    source.into(),
                    ordinal.into(),
                    col.kind,
                ));
            }
        }
    }
    Ok(fields)
}

/// Whether a single-source projection retains a guaranteed-unique per-file key column.
#[derive(Clone, Copy, PartialEq, Eq)]
enum KeyUniqueness {
    /// Output rows are guaranteed unique without deduplication.
    Unique,
    /// Output rows may contain duplicates and require deduplication.
    NonUnique,
}

/// Find the logical column ordinal of physical column `0` (`id`) in a `TreeForm::Elements` source.
fn elements_id_column(
    columns: &[ryo_table::ColumnNumber],
    shape: &Shape,
) -> Option<ryo_table::ColumnNumber> {
    if columns.is_empty() {
        (!ryo_table::table::service::columns(shape).is_empty()).then_some(0_u32.into())
    } else {
        let pos = columns.iter().position(|&col| u32::from(col) == 0)?;
        let Ok(col) = u32::try_from(pos) else {
            return None;
        };
        Some(ryo_table::ColumnNumber::from(col))
    }
}

/// Map an upstream input's unique key column through `node.summary.columns`.
fn mapped_unique_output(
    node: &BoundNode,
    input_ord: crate::operator_catalog::concepts::tokens::types::SourceOrdinal,
    in_key: ryo_table::ColumnNumber,
) -> Option<ryo_table::ColumnNumber> {
    use crate::prepare::types::ColumnOrigin;
    let target = usize::from(input_ord);
    for (out_idx, origin) in node.summary.columns.iter().enumerate() {
        if let ColumnOrigin::Input { input, column } = origin
            && usize::from(*input) == target
            && *column == in_key
        {
            let Ok(col) = u32::try_from(out_idx) else {
                return None;
            };
            return Some(ryo_table::ColumnNumber::from(col));
        }
    }
    None
}

/// Resolve a guaranteed per-file unique key column on input `input_ord` of `node`, tracing
/// through row-preserving per-file operators back to `TreeForm::Elements` (`id` = physical col 0).
fn source_unique_key(
    program: &PreparedProgram,
    node: &BoundNode,
    input_ord: crate::operator_catalog::concepts::tokens::types::SourceOrdinal,
    depth: ryo_table::Count,
) -> Option<ryo_table::ColumnNumber> {
    use crate::prepare::types::{BoundSource, Producer, StepScope, TreeForm};
    if usize::from(depth) >= 16 || node.lifetime != StepScope::PerFile {
        return None;
    }
    let idx = usize::from(input_ord);
    match (node.sources.get(idx), node.producers.get(idx)) {
        (
            Some(BoundSource::Tree {
                form: TreeForm::Elements,
                columns,
                ..
            }),
            Some(Producer::Relation(_)),
        ) => elements_id_column(columns, node.source_shapes.get(idx)?),
        (Some(BoundSource::Node(up_id)), Some(Producer::Node(prod_id))) if up_id == prod_id => {
            let up = program
                .as_ref()
                .nodes
                .get(crate::prepare::concepts::demands::service::plan_index(*up_id).0)?;
            if up.lifetime != StepScope::PerFile || up.fault.is_some() {
                return None;
            }
            let next_depth = ryo_table::Count::from(usize::from(depth) + 1);
            match &up.call {
                Call::Base(_) => source_unique_key(program, up, 0.into(), next_depth),
                Call::Select(_) if up.producers.len() == 1 => {
                    let in_key = source_unique_key(program, up, 0.into(), next_depth)?;
                    mapped_unique_output(up, 0.into(), in_key)
                }
                Call::Project(_) | Call::Antijoin(_) | Call::Order(_) | Call::Extend(_) => {
                    let in_key = source_unique_key(program, up, 0.into(), next_depth)?;
                    mapped_unique_output(up, 0.into(), in_key)
                }
                Call::Difference(args) | Call::Intersection(args) => {
                    let left_pos = args
                        .written_inputs
                        .0
                        .iter()
                        .position(|step| *step == args.left)?;
                    let left_ord =
                        crate::operator_catalog::concepts::tokens::types::SourceOrdinal::from(
                            left_pos,
                        );
                    let in_key = source_unique_key(program, up, left_ord, next_depth)?;
                    mapped_unique_output(up, left_ord, in_key)
                }
                Call::Select(_)
                | Call::AsOf(_)
                | Call::Axis(_)
                | Call::Capture(_)
                | Call::Closure(_)
                | Call::Cycles(_)
                | Call::FitsRendered(_)
                | Call::Follow(_)
                | Call::GroupCount(_)
                | Call::GroupDigest(_)
                | Call::GroupMax(_)
                | Call::GroupMin(_)
                | Call::GroupOrdinal(_)
                | Call::OrderedDfs(_)
                | Call::OrderedMatch(_)
                | Call::Prefixes(_)
                | Call::Rank(_)
                | Call::RenderSyntax(_)
                | Call::Replace(_)
                | Call::Rows(_)
                | Call::SourceMatches(_)
                | Call::SpanBetween(_)
                | Call::SpanBounds(_)
                | Call::SubtreeClass(_)
                | Call::Union(_)
                | Call::Words(_)
                | Call::Worklist(_) => None,
            }
        }
        _ => None,
    }
}

/// Report whether a single-source projection retains a guaranteed-unique per-file key column.
fn preserves_unique_key(
    program: &PreparedProgram,
    node_id: PlanNodeId,
    values: &[crate::compare::types::Scalar],
) -> KeyUniqueness {
    let Some(node) = program
        .as_ref()
        .nodes
        .get(crate::prepare::concepts::demands::service::plan_index(node_id).0)
    else {
        return KeyUniqueness::NonUnique;
    };
    let Some(key_col) = source_unique_key(program, node, 0.into(), ryo_table::Count::from(0))
    else {
        return KeyUniqueness::NonUnique;
    };
    let kept = values.iter().any(|expr| {
        matches!(
            expr,
            crate::compare::types::Scalar::Column(src, col, _)
                if usize::from(*src) == 0 && *col == key_col
        )
    });
    if kept {
        KeyUniqueness::Unique
    } else {
        KeyUniqueness::NonUnique
    }
}

/// Assemble a bound `Selection` from its bound condition, values, and deferred pattern fault.
pub(crate) fn build_selection(
    program: &PreparedProgram,
    node: PlanNodeId,
    shapes: &[&Shape],
    condition: crate::compare::types::Scalar,
    values: Vec<crate::compare::types::Scalar>,
    admission: Option<Box<OperatorFault>>,
) -> Selection {
    let distinct = matches!(shapes, [source] if values.len() < ryo_table::table::service::columns(source).len())
        && values
            .iter()
            .all(|value| matches!(value, crate::compare::types::Scalar::Column(..)))
        && preserves_unique_key(program, node, &values) == KeyUniqueness::NonUnique;
    Selection {
        admission,
        candidates: crate::operator_catalog::concepts::select_execution::service::candidates(
            &condition,
            shapes.len().into(),
        ),
        values,
        condition,
        multiplicity: if distinct {
            crate::operator_catalog::collections::operators::select::types::Multiplicity::Distinct
        } else {
            crate::operator_catalog::collections::operators::select::types::Multiplicity::All
        },
    }
}

/// Fork a cached worker-scoped step binding if `node` already carries one in `program`.
pub(crate) fn fork_worker_binding(
    program: &PreparedProgram,
    node: PlanNodeId,
) -> Result<Option<crate::kernels::concepts::recipe::types::BoundOperation>, OperatorFault> {
    use crate::kernels::concepts::recipe::types::{BoundOperation, RecipeScope};
    let Some(bound) = program
        .as_ref()
        .nodes
        .get(crate::prepare::concepts::demands::service::plan_index(node).0)
    else {
        return Err(OperatorFault::NotRun);
    };
    let existing = bound
        .binding
        .as_ref()
        .filter(|step| step.as_ref().as_ref().scope == RecipeScope::Worker)
        .map(|step| &step.as_ref().as_ref().data);
    Ok(match existing {
        Some(BoundOperation::Select(selection)) => Some(BoundOperation::Select(
            crate::operator_catalog::collections::operators::select::item::fork(selection),
        )),
        Some(BoundOperation::Pattern(pattern)) => Some(BoundOperation::Pattern(pattern.clone())),
        None
        | Some(
            BoundOperation::Read
            | BoundOperation::Columns(_)
            | BoundOperation::Rows(_)
            | BoundOperation::Ranks(_),
        ) => None,
    })
}

/// Package a bound operation into a `PreparedStep` with graph or worker scope.
pub(crate) fn wrap_step(
    name: crate::operator_catalog::concepts::name::types::OperatorName,
    data: crate::kernels::concepts::recipe::types::BoundOperation,
) -> crate::kernels::concepts::recipe::types::PreparedStep {
    use crate::kernels::concepts::recipe::types::{
        BoundOperation, PreparedStep, RecipeScope, StepRecipe,
    };
    let worker_scoped = matches!(&data, BoundOperation::Pattern(Ok(_)))
        || matches!(&data, BoundOperation::Select(sel) if crate::operator_catalog::collections::operators::select::item::matcher(sel).is_some());
    PreparedStep::from(StepRecipe {
        name,
        scope: if worker_scoped {
            RecipeScope::Worker
        } else {
            RecipeScope::Graph
        },
        data,
    })
}

/// Arrange the two opened select readers in schema order (`[0, 1]`) after partner probing.
pub(crate) fn order_pair_readers<R>(
    partner: crate::operator_catalog::concepts::tokens::types::SourceOrdinal,
    kept: R,
    matched: R,
) -> [R; 2] {
    if usize::from(partner) == 0 {
        [matched, kept]
    } else {
        [kept, matched]
    }
}

/// Choose the driving (kept) input ordinal for a two-source select given `partner`.
pub(crate) fn kept_ordinal(
    partner: crate::operator_catalog::concepts::tokens::types::SourceOrdinal,
) -> crate::operator_catalog::concepts::tokens::types::SourceOrdinal {
    if usize::from(partner) == 0 {
        1.into()
    } else {
        0.into()
    }
}
