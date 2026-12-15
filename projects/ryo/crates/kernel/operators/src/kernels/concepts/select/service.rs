//! Recognize seeded closure joins and project discovered destinations without invoking collaborators.
use super::interface::SelectServicePort;
use super::types::{AccessPath, Admission, CandidateSource};
use crate::kernels::concepts::partitions::schema::GraphColumns;
use crate::kernels::schema::GraphScratch;
use crate::operands::types::EdgeKeys;
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, ProjectedColumn, Selection,
};
use crate::operator_catalog::concepts::predicate_terms::interface::PredicateTermsServicePort;
use crate::operator_catalog::concepts::selection_recipe::interface::SelectionRecipeServicePort as _;

use crate::operator_catalog::concepts::select_execution::schema::SeedProjection;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{EdgeArguments, OperatorCall as Call, SelectArguments};
use crate::prepare::types::{BoundNode, Consumers, PreparedProgram, Producer};
use crate::run::types::{FileBuffers, NodeRows};
use crate::steps::types::PlanNodeId;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::Instruments;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_fill::interface::TableFillServicePort;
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
    let projection = select.seed_projection(arguments)?;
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
    let mut fields = projection
        .terms
        .iter()
        .filter_map(PredicateTermsServicePort::projected_column)
        .map(|term| (writer.take(), bind_column(driver, term)))
        .collect::<Vec<_>>();
    let keys = driver.column(projection.key);
    let residuals = projection.residual.map(|column| driver.column(column));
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
            )?;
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
