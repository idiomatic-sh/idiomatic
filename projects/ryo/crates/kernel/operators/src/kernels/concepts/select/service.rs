//! Recognize seeded closure joins and project discovered destinations without invoking collaborators.
use super::interface::SelectServicePort;
use super::types::{AccessPath, Admission, CandidateSource};
use crate::compare::types::Scalar;
use crate::kernels::concepts::graph_index::interface::GraphIndexServicePort as _;
use crate::kernels::concepts::partitions::schema::GraphColumns;
use crate::kernels::concepts::recipe::types::{
    BoundOperation, PreparedStep, RecipeScope, StepRecipe,
};
use crate::kernels::schema::{Destinations, Endpoints, GraphScratch};
use crate::kernels::types::Evaluation;
use crate::operands::types::{EdgeKeys, FileDomain};
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, Multiplicity, ProjectedColumn, Selection,
};
use crate::run::concepts::writers::interface::WriterStoreServicePort as _;

use crate::operator_catalog::concepts::select_execution::service as select_execution;
use crate::operator_catalog::concepts::select_execution::service::{
    SeedProjection, projected_column,
};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{
    EdgeArguments, OperatorCall as Call, OperatorName, SelectArguments,
};
use crate::prepare::types::{BoundNode, Consumers, PreparedProgram, Producer};
use crate::run::concepts::row_groups::schema::{DistinctRows, Occurrence};
use crate::run::types::{FileBuffers, NodeRows};
use crate::steps::types::PlanNodeId;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::Instruments;
use rustc_hash::FxHashSet;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_fill::interface::TableFillServicePort;
use ryo_table::table_read::interface::TableReadServicePort;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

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
    let projection = select_execution::seed_projection(select, arguments)?;
    let [_, Producer::Node(closure_id)] = node.producers.as_slice() else {
        return None;
    };
    let closure_node = program
        .as_ref()
        .nodes
        .get(crate::prepare::concepts::demands::service::plan_index(*closure_id).0)?;
    if closure_node.consumers != Consumers::Single
        || buffers.scratch.protected.contains(closure_id)
        || !matches!(buffers.rows(*closure_id), NodeRows::Absent)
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
    D: TableColumnsServicePort,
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
    driver: &impl TableColumnsServicePort,
    columns: &GraphColumns<impl ColumnReadServicePort>,
    scratch: &mut GraphScratch,
    store: &mut S,
    mut writer: S::Writer,
) -> Result<S::Table, OperatorFault>
where
    S: Tables,
{
    let mut fields = select_execution::seed_terms(projection)
        .iter()
        .filter_map(projected_column)
        .map(|term| (writer.take(), bind_column(driver, term)))
        .collect::<Vec<_>>();
    let keys = driver.column(select_execution::seed_key(projection));
    let residuals = select_execution::seed_residual(projection).map(|column| driver.column(column));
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
        TableFillServicePort::column(&mut writer, field);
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
    file_domain: FileDomain,
) -> Result<Option<Vec<<S as TableColumnsServicePort>::Cursor<'a>>>, OperatorFault>
where
    S: TableReadServicePort,
{
    match select.multiplicity {
        Multiplicity::Distinct => {
            let [source] = inputs else {
                return Err(OperatorFault::ShapeMismatch);
            };
            let has_non_file = file_domain == FileDomain::SingleFileClean
                && select.values.iter().any(|expr| {
                    matches!(
                        expr,
                        Scalar::Column(_, _, kind)
                            if *kind != CellKind::File
                    )
                });
            let mut cursors = Vec::with_capacity(select.values.len());
            for expr in &select.values {
                match expr {
                    Scalar::Column(_, column, kind) => {
                        if has_non_file && *kind == CellKind::File {
                            continue;
                        }
                        cursors.push(source.column(*column));
                    }
                    Scalar::Value(..)
                    | Scalar::Compare(..)
                    | Scalar::And(..)
                    | Scalar::Or(..)
                    | Scalar::Not(_)
                    | Scalar::Member(..)
                    | Scalar::MemberSet(..)
                    | Scalar::Test(..)
                    | Scalar::RejectedPattern(..)
                    | Scalar::Call(..) => {
                        return Err(OperatorFault::ShapeMismatch);
                    }
                }
            }
            Ok(Some(cursors))
        }
        Multiplicity::All => Ok(None),
    }
}

/// Index closure edges for a seeded traversal target.
pub(crate) fn index_seeded<'a, S>(
    graph: &mut GraphScratch,
    target: &SeededTarget<'_>,
    edges: &'a S::Reader<'a>,
) -> Result<GraphColumns<<S::Reader<'a> as TableColumnsServicePort>::Cursor<'a>>, OperatorFault>
where
    S: Tables,
{
    edges
        .index_graph(
            graph,
            Endpoints {
                start: &target.closure.source,
                end: &target.closure.destination,
            },
            &[],
            target.edge_shape,
            Destinations::Reachable,
        )
        .map_err(crate::kernels::concepts::traversal::service::graph_fault)
}

/// Complete a seeded closure projection once adjacency indexing has succeeded.
pub(crate) fn finish_seeded_table<D, S, P, R>(
    run: &mut Evaluation<'_, D, S, P, R>,
    target: &SeededTarget<'_>,
    driving: &S::Reader<'_>,
    destination: &GraphColumns<impl ColumnReadServicePort>,
) -> Result<(), OperatorFault>
where
    S: Tables,
{
    let out = run.buffers.store.writer(
        &mut run.buffers.scratch,
        run.node,
        StoredReadServicePort::rows(driving),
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
    current: &[RowNumber],
    seen: &mut DistinctRows,
) -> Result<Occurrence, OperatorFault>
where
    C: ColumnReadServicePort,
{
    let Some(keys) = unique else {
        return Ok(Occurrence::First);
    };
    let [one] = current else {
        return Err(OperatorFault::ShapeMismatch);
    };
    Ok(crate::run::concepts::row_groups::service::first(
        seen, keys, *one,
    ))
}

/// Collect all distinct column references across `shapes` for `SelectedColumns::All`.
pub(crate) fn all_selected_columns(shapes: &[&Shape]) -> Result<Vec<Scalar>, OperatorFault> {
    let mut names = FxHashSet::default();
    let mut fields = Vec::new();
    for (source, shape) in shapes.iter().enumerate() {
        for (idx, col) in shape.as_ref().iter().enumerate() {
            if names.insert(&col.name) {
                let ordinal = u32::try_from(idx).map_err(|_err| OperatorFault::ShapeMismatch)?;
                fields.push(Scalar::Column(source.into(), ordinal.into(), col.kind));
            }
        }
    }
    Ok(fields)
}

impl From<&Candidates> for CandidateSource {
    fn from(candidates: &Candidates) -> Self {
        match candidates {
            Candidates::All => Self::Scan,
            Candidates::Literal { column, key } => Self::Literal {
                column: *column,
                key: *key,
            },
            Candidates::Member { column, keys } => Self::Member {
                column: *column,
                keys: keys.len().into(),
            },
            Candidates::Pair { left, right } => Self::Pair {
                left: *left,
                right: *right,
            },
        }
    }
}

/// Policy measured by the worker's recorder.
#[derive(Clone)]
pub(super) struct SelectService<I> {
    /// Records decisions made during binding.
    kit: I,
}

impl<I: Instruments> SelectService<I> {
    /// Use the supplied recorder for all planning decisions.
    pub(super) const fn new(kit: I) -> Self {
        Self { kit }
    }
}

impl<I: Instruments> SelectServicePort for SelectService<I> {
    fn build_selection(&self, source: CandidateSource, admission: Admission) -> AccessPath {
        let kit = &self.kit;
        let point = concat!(module_path!(), stringify!(::build_selection)).into();
        let start = kit.enter(point);
        let answer = match source {
            CandidateSource::Scan => AccessPath::Scan,
            CandidateSource::Literal { .. }
            | CandidateSource::Member { .. }
            | CandidateSource::Pair { .. } => AccessPath::Probe,
        };
        let outcome = match admission {
            Admission::Deferred => stringify!(Deferred),
            Admission::Admitted => stringify!(Admitted),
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
) -> Result<Option<BoundOperation>, OperatorFault> {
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
pub(crate) fn wrap_step(name: OperatorName, data: BoundOperation) -> PreparedStep {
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
