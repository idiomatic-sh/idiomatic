//! Project discoveries without materializing the full transitive closure.
use super::interface::SeededWalkServicePort as _;
use super::interface::{SeededProjectionServicePort, SeededWalkBindingServicePort};
use crate::operator_catalog::collections::operators::select::types::ProjectedColumn;
use crate::operator_catalog::concepts::columns::schema::RowNumbers;
use crate::operator_catalog::concepts::select_execution::schema::SeedProjection;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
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

/// Exclusive graph and output loan for one seeded selection.
pub(super) struct SeededProjectionService<'a, I, D, W, S: Tables> {
    /// Worker recorder shared by every projected destination.
    kit: &'a I,
    /// Already opened driver.
    driver: &'a D,
    /// Indexed graph and cache shared across driver rows.
    walks: W,
    /// Reclaims the writer on failure.
    store: &'a mut S,
    /// Output opened by the caller.
    writer: S::Writer,
}

impl<'a, I: Instruments, D, W, S: Tables> SeededProjectionService<'a, I, D, W, S> {
    /// Keep all readers and graph storage borrowed until the writer is returned.
    pub(super) const fn new(
        kit: &'a I,
        driver: &'a D,
        walks: W,
        store: &'a mut S,
        writer: S::Writer,
    ) -> Self {
        Self {
            kit,
            driver,
            walks,
            store,
            writer,
        }
    }
}

impl<I: Instruments, D: TableColumnsServicePort, W: SeededWalkBindingServicePort, S: Tables>
    SeededProjectionServicePort for SeededProjectionService<'_, I, D, W, S>
{
    type Table = S::Table;
    fn project_seed(self, projection: &SeedProjection<'_>) -> Result<Self::Table, OperatorFault> {
        let Self {
            kit,
            driver,
            mut walks,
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
                        let _reset_work = W::Walk::from((&mut walks, |reached| {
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
                                field.push(word);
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
