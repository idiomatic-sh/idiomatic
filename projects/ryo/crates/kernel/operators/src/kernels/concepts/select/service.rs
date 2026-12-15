//! Recognize seeded closure joins and project discovered destinations without invoking collaborators.
use crate::kernels::concepts::graph_index::interface::GraphIndexServicePort as _;
use crate::operands::types::EdgeKeys;
use crate::operator_catalog::collections::operators::select::types::{ProjectedColumn, Selection};
use crate::operator_catalog::concepts::select_execution::service::{
    SeedProjection, projected_column, seed_key, seed_projection, seed_residual, seed_terms,
};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::EdgeArguments;
use crate::operator_catalog::types::OperatorCall as Call;
use crate::operator_catalog::types::SelectArguments;
use crate::prepare::types::{BoundNode, PreparedProgram};
use crate::run::types::{FileBuffers, NodeRows};
use crate::steps::types::PlanNodeId;
use ryo_table::{
    column_read::interface::ColumnReadServicePort as _, table::schema::Shape,
    worker_tables::interface::WorkerTablesServicePort as Tables,
};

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
        || buffers.scratch.protected.contains(closure_id)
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
    D: ryo_table::table_columns::interface::TableColumnsServicePort,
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
    driver: &impl ryo_table::table_columns::interface::TableColumnsServicePort,
    columns: &crate::kernels::concepts::partitions::schema::GraphColumns<
        impl ryo_table::column_read::interface::ColumnReadServicePort,
    >,
    scratch: &mut crate::kernels::schema::GraphScratch,
    store: &mut S,
    mut writer: S::Writer,
) -> Result<S::Table, OperatorFault>
where
    S: Tables,
{
    use ryo_table::{
        table_fill::interface::TableFillServicePort as _,
        table_write::interface::TableWriteServicePort as _,
    };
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
        ryo_table::table_fill::interface::TableFillServicePort::column(&mut writer, field);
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
    file_domain: crate::operands::types::FileDomain,
) -> Result<
    Option<Vec<<S as ryo_table::table_columns::interface::TableColumnsServicePort>::Cursor<'a>>>,
    OperatorFault,
>
where
    S: ryo_table::table_read::interface::TableReadServicePort,
{
    match select.multiplicity {
        crate::operator_catalog::collections::operators::select::types::Multiplicity::Distinct => {
            let [source] = inputs else {
                return Err(OperatorFault::ShapeMismatch);
            };
            let has_non_file = file_domain == crate::operands::types::FileDomain::SingleFileClean
                && select.values.iter().any(|expr| {
                    matches!(
                        expr,
                        crate::compare::types::Scalar::Column(_, _, kind)
                            if *kind != ryo_table::table::types::CellKind::File
                    )
                });
            let mut cursors = Vec::with_capacity(select.values.len());
            for expr in &select.values {
                match expr {
                    crate::compare::types::Scalar::Column(_, column, kind) => {
                        if has_non_file && *kind == ryo_table::table::types::CellKind::File {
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
        <S::Reader<'a> as ryo_table::table_columns::interface::TableColumnsServicePort>::Cursor<'a>,
    >,
    OperatorFault,
>
where
    S: Tables,
{
    edges
        .index_graph(
            graph,
            crate::kernels::schema::Endpoints {
                start: &target.closure.source,
                end: &target.closure.destination,
            },
            &[],
            target.edge_shape,
            crate::kernels::schema::Destinations::Reachable,
        )
        .map_err(crate::kernels::concepts::traversal::service::graph_fault)
}

/// Complete a seeded closure projection once adjacency indexing has succeeded.
pub(crate) fn finish_seeded_table<D, S, P, R>(
    run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
    target: &SeededTarget<'_>,
    driving: &S::Reader<'_>,
    destination: &crate::kernels::concepts::partitions::schema::GraphColumns<
        impl ryo_table::column_read::interface::ColumnReadServicePort,
    >,
) -> Result<(), OperatorFault>
where
    S: Tables,
{
    let out = crate::run::concepts::writers::service::writer(
        run.buffers,
        run.node,
        ryo_table::stored_read::interface::StoredReadServicePort::rows(driving),
    )?;
    let state = &mut run.buffers.scratch;
    let table = seeded_closure(
        &target.projection,
        driving,
        destination,
        &mut state.graph,
        &mut run.buffers.store,
        out,
    )?;
    crate::run::service::publish(run, table);
    Ok(())
}

/// Check whether the current single-source candidate row has already been emitted.
pub(crate) fn is_repeated<C>(
    unique: Option<&[C]>,
    current: &[ryo_table::table::types::RowNumber],
    seen: &mut crate::run::concepts::row_groups::schema::DistinctRows,
) -> Result<crate::run::concepts::row_groups::schema::Occurrence, OperatorFault>
where
    C: ryo_table::column_read::interface::ColumnReadServicePort,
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
        for (idx, col) in shape.as_ref().iter().enumerate() {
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

impl<Owner: crate::operator_catalog::concepts::observation::interface::ObservationServicePort>
    super::interface::SelectServicePort for Owner
{
    fn build_selection(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        shapes: &[&Shape],
        condition: crate::compare::types::Scalar,
        values: Vec<crate::compare::types::Scalar>,
        admission: Option<Box<OperatorFault>>,
    ) -> Selection {
        use instrumentation::Instruments as _;
        let kit = self.operation_observer();
        let point = concat!(module_path!(), stringify!(::build_selection)).into();
        let start = kit.enter(point);
        let answer = {
            use crate::kernels::concepts::select_uniqueness::interface::SelectUniquenessServicePort as _;
            use crate::operator_catalog::concepts::select_execution::interface::SelectExecutionServicePort as _;
            let multiplicity = self.select_multiplicity(program, node, shapes, &condition, &values);
            Selection {
                admission,
                candidates: self.plan_candidates(&condition, shapes.len().into()),
                values,
                condition,
                multiplicity,
            }
        };
        let outcome = if answer.admission.is_some() {
            stringify!(Deferred)
        } else {
            stringify!(Admitted)
        };
        kit.outcome(point, outcome.into());
        kit.leave(start, &[]);
        answer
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
            crate::operator_catalog::concepts::select_execution::service::fork(selection),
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
    name: crate::operator_catalog::types::OperatorName,
    data: crate::kernels::concepts::recipe::types::BoundOperation,
) -> crate::kernels::concepts::recipe::types::PreparedStep {
    use crate::kernels::concepts::recipe::types::{
        BoundOperation, PreparedStep, RecipeScope, StepRecipe,
    };
    let worker_scoped = matches!(&data, BoundOperation::Pattern(Ok(_)))
        || matches!(&data, BoundOperation::Select(sel) if crate::operator_catalog::concepts::select_execution::service::matcher(sel).is_some());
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
