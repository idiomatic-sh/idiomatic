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
        || buffers.as_ref().protected.contains(closure_id)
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

/// Find the logical column ordinal of a physical column in a native `TreeForm` source.
fn tree_physical_column(
    columns: &[ryo_table::ColumnNumber],
    shape: &Shape,
    physical: ryo_table::ColumnNumber,
) -> Option<ryo_table::ColumnNumber> {
    if columns.is_empty() {
        let idx = usize::try_from(u32::from(physical)).unwrap_or(usize::MAX);
        (idx < ryo_table::table::service::columns(shape).len()).then_some(physical)
    } else {
        let pos = columns.iter().position(|&col| col == physical)?;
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

/// Resolve the output column ordinal for a single-key group operator.
fn single_group_key(
    shape: &Shape,
    keys: &[ryo_table::ColumnName],
) -> Option<ryo_table::ColumnNumber> {
    let [key_name] = keys else {
        return None;
    };
    let pos = ryo_table::table::service::columns(shape)
        .iter()
        .position(|col| &col.name == key_name)?;
    let Ok(col) = u32::try_from(pos) else {
        return None;
    };
    Some(ryo_table::ColumnNumber::from(col))
}

/// Resolve a guaranteed per-file unique key column on input `input_ord` of `node`, tracing
/// through row-preserving per-file operators back to unique tree keys or single-key groups.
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
                form: TreeForm::Elements | TreeForm::Places,
                columns,
                ..
            }),
            Some(Producer::Relation(_)),
        ) => tree_physical_column(columns, node.source_shapes.get(idx)?, 0_u32.into()),
        (
            Some(BoundSource::Tree {
                form: TreeForm::Edges,
                columns,
                ..
            }),
            Some(Producer::Relation(_)),
        ) => tree_physical_column(columns, node.source_shapes.get(idx)?, 1_u32.into()),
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
                Call::Project(_)
                | Call::Antijoin(_)
                | Call::Order(_)
                | Call::Extend(_)
                | Call::SpanBounds(_)
                | Call::SpanBetween(_)
                | Call::RenderSyntax(_)
                | Call::FitsRendered(_)
                | Call::Replace(_)
                | Call::Capture(_) => {
                    let in_key = source_unique_key(program, up, 0.into(), next_depth)?;
                    mapped_unique_output(up, 0.into(), in_key)
                }
                Call::GroupCount(args) => single_group_key(&up.shape, &args.keys),
                Call::GroupDigest(args) => single_group_key(&up.shape, &args.keys),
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
                | Call::Closure(_)
                | Call::Cycles(_)
                | Call::Follow(_)
                | Call::GroupMax(_)
                | Call::GroupMin(_)
                | Call::GroupOrdinal(_)
                | Call::OrderedDfs(_)
                | Call::OrderedMatch(_)
                | Call::Prefixes(_)
                | Call::Rank(_)
                | Call::Rows(_)
                | Call::SourceMatches(_)
                | Call::SubtreeClass(_)
                | Call::Union(_)
                | Call::Words(_)
                | Call::Worklist(_) => None,
            }
        }
        _ => None,
    }
}

/// Report whether a two-source equijoin is a guaranteed-unique many-to-1 join preserving the driving key.
fn preserves_pair_unique_key(
    program: &PreparedProgram,
    node_id: PlanNodeId,
    condition: &crate::compare::types::Scalar,
    values: &[crate::compare::types::Scalar],
) -> KeyUniqueness {
    use crate::compare::types::{Comparator, Scalar};
    let Some(node) = program
        .as_ref()
        .nodes
        .get(crate::prepare::concepts::demands::service::plan_index(node_id).0)
    else {
        return KeyUniqueness::NonUnique;
    };
    let (Some(k0), Some(k1)) = (
        source_unique_key(program, node, 0.into(), ryo_table::Count::from(0)),
        source_unique_key(program, node, 1.into(), ryo_table::Count::from(0)),
    ) else {
        return KeyUniqueness::NonUnique;
    };
    let mut conjuncts = Vec::new();
    crate::operator_catalog::concepts::select_execution::service::flatten_conjuncts(
        condition,
        &mut conjuncts,
    );
    let mut eq_on_k1 = false;
    let mut eq_on_k0 = false;
    for conjunct in conjuncts {
        let Scalar::Compare(Comparator::Equal, left, right) = conjunct else {
            continue;
        };
        let (Scalar::Column(ls, lc, lk), Scalar::Column(rs, rc, rk)) =
            (left.as_ref(), right.as_ref())
        else {
            continue;
        };
        if lk != rk || *lk == ryo_table::CellKind::File {
            continue;
        }
        if (usize::from(*ls) == 0 && usize::from(*rs) == 1 && *rc == k1)
            || (usize::from(*rs) == 0 && usize::from(*ls) == 1 && *lc == k1)
        {
            eq_on_k1 = true;
        }
        if (usize::from(*ls) == 1 && usize::from(*rs) == 0 && *rc == k0)
            || (usize::from(*rs) == 1 && usize::from(*ls) == 0 && *lc == k0)
        {
            eq_on_k0 = true;
        }
    }
    let keeps_0 = values.iter().any(
        |expr| matches!(expr, Scalar::Column(src, col, _) if usize::from(*src) == 0 && *col == k0),
    );
    let keeps_1 = values.iter().any(
        |expr| matches!(expr, Scalar::Column(src, col, _) if usize::from(*src) == 1 && *col == k1),
    );
    if (eq_on_k1 && keeps_0) || (eq_on_k0 && keeps_1) {
        KeyUniqueness::Unique
    } else {
        KeyUniqueness::NonUnique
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
    let all_direct_cols = values
        .iter()
        .all(|value| matches!(value, crate::compare::types::Scalar::Column(..)));
    let single_distinct = matches!(shapes, [source] if values.len() < ryo_table::table::service::columns(source).len())
        && all_direct_cols
        && preserves_unique_key(program, node, &values) == KeyUniqueness::NonUnique;
    let multi_distinct = shapes.len() > 1
        && !values.is_empty()
        && all_direct_cols
        && program
            .as_ref()
            .nodes
            .get(crate::prepare::concepts::demands::service::plan_index(node).0)
            .is_some_and(|bound| {
                bound.profile.multiplicity_blind
                    == crate::prepare::types::MultiplicityBlindness::Blind
            })
        && values.len()
            < shapes
                .iter()
                .map(|shape| ryo_table::table::service::columns(shape).len())
                .sum::<usize>()
        && !(shapes.len() == 2
            && preserves_pair_unique_key(program, node, &condition, &values)
                == KeyUniqueness::Unique);
    let distinct = single_distinct || multi_distinct;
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
