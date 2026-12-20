//! Project discoveries without materializing the full transitive closure.
use super::interface::SeededProjectionServicePort;
use crate::kernels::concepts::graph_index_binding::interface::GraphIndexBindingServicePort;
use crate::kernels::concepts::graph_index_binding::interface::SeededWalkServicePort as _;
use crate::kernels::concepts::partitions::schema::GraphColumns;
use crate::kernels::concepts::seeded_projection_binding::interface::SeededProjectionBindingServicePort;
use crate::kernels::schema::GraphScratch;
use crate::operator_catalog::collections::operators::select::types::ProjectedColumn;
use crate::operator_catalog::concepts::paired_columns::schema::RowNumbers;
use crate::operator_catalog::concepts::select_execution::schema::SeedProjection;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_fill::interface::TableFillServicePort;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
/// Read from the current driver row or the closure endpoints already in the traversal.
enum ProjectedValue<C> {
    /// Borrowed once for the output column.
    Driver(C),
    /// The requested closure root.
    Origin,
    /// An endpoint discovered by the traversal.
    Destination,
}

/// The configured worker has no readers or writer until it opens a projection.
#[derive(Clone)]
pub(super) struct SeededProjectionService<I, D = (), G = (), C = (), H = (), S = (), W = ()> {
    /// Instrumentation chosen at the edge.
    kit: I,
    /// Already opened driver.
    driver: D,
    /// Resolve each origin through the selected graph worker.
    graph: G,
    /// Indexed edges for all rows.
    columns: C,
    /// Current graph scratch.
    scratch: H,
    /// Store that reclaims a writer on error.
    store: S,
    /// Output opened by the caller.
    writer: W,
}

impl<
    'a,
    I: Instruments,
    D: TableColumnsServicePort,
    G: GraphIndexBindingServicePort,
    C: ColumnReadServicePort,
    S: Tables,
> SeededProjectionServicePort
    for SeededProjectionService<
        &'a I,
        &'a D,
        &'a G,
        &'a GraphColumns<C, G::State>,
        &'a mut GraphScratch,
        &'a mut S,
        S::Writer,
    >
{
    type Table = S::Table;
    fn project_seed(self, projection: &SeedProjection<'_>) -> Result<Self::Table, OperatorFault> {
        let Self {
            kit,
            driver,
            graph,
            columns,
            scratch,
            store,
            mut writer,
        } = self;
        kit.measure_result(
            concat!(module_path!(), stringify!(::), stringify!(project_seed)).into(),
            || {
                let bind_column = |term: ProjectedColumn| {
                    if usize::from(term.source) == 0 {
                        ProjectedValue::Driver(driver.column(term.column))
                    } else if u32::from(term.column) == 0 {
                        ProjectedValue::Origin
                    } else {
                        ProjectedValue::Destination
                    }
                };
                let mut fields = projection
                    .terms
                    .iter()
                    .filter_map(Option::<ProjectedColumn>::from)
                    .map(|term| (writer.take(), bind_column(term)))
                    .collect::<Vec<_>>();
                let keys = driver.column(projection.key);
                let residuals = projection.residual.map(|column| driver.column(column));
                let walked = (|| {
                    for number in RowNumbers::try_from(driver.rows())? {
                        let origin = keys.at(number);
                        if u64::from(origin) == u64::MAX {
                            continue;
                        }
                        let residual = residuals.as_ref().map(|cursor| cursor.at(number));
                        G::Walk::from((graph, columns, &mut *scratch, |reached| {
                            if residual
                                .is_some_and(|key| key != reached || u64::from(key) == u64::MAX)
                            {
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
                                field.0.push(word);
                            }
                        }))
                        .reachable_from(&[], origin)?;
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
            },
        )
    }
}

impl<I: Instruments> SeededProjectionService<I> {
    /// Retain the selected instrumentation for subsequent loans.
    pub(super) const fn new(kit: I) -> Self {
        Self {
            kit,
            driver: (),
            graph: (),
            columns: (),
            scratch: (),
            store: (),
            writer: (),
        }
    }
}
impl<I: Instruments> SeededProjectionBindingServicePort for SeededProjectionService<I> {
    type Kit = I;
    fn observer(&self) -> &I {
        &self.kit
    }
    type Session<'a, D, G, C, S>
        = SeededProjectionService<
        &'a I,
        &'a D,
        &'a G,
        &'a GraphColumns<C, G::State>,
        &'a mut GraphScratch,
        &'a mut S,
        S::Writer,
    >
    where
        Self: 'a,
        D: TableColumnsServicePort + 'a,
        G: GraphIndexBindingServicePort + 'a,
        C: ColumnReadServicePort + 'a,
        S: Tables + 'a;
}
impl<'a, I: Instruments, D, G, C, S, B: SeededProjectionBindingServicePort<Kit = I>>
    From<(
        &'a B,
        &'a D,
        &'a G,
        &'a GraphColumns<C, G::State>,
        &'a mut GraphScratch,
        &'a mut S,
        S::Writer,
    )>
    for SeededProjectionService<
        &'a I,
        &'a D,
        &'a G,
        &'a GraphColumns<C, G::State>,
        &'a mut GraphScratch,
        &'a mut S,
        S::Writer,
    >
where
    D: TableColumnsServicePort + 'a,
    G: GraphIndexBindingServicePort + 'a,
    C: ColumnReadServicePort + 'a,
    S: Tables + 'a,
{
    fn from(
        (binding, driver, graph, columns, scratch, store, writer): (
            &'a B,
            &'a D,
            &'a G,
            &'a GraphColumns<C, G::State>,
            &'a mut GraphScratch,
            &'a mut S,
            S::Writer,
        ),
    ) -> Self {
        Self {
            kit: binding.observer(),
            driver,
            graph,
            columns,
            scratch,
            store,
            writer,
        }
    }
}
