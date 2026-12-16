//! Replay projected keys against captured rows using an independent grouping oracle.
use crate::fixtures::{self, Oracle};
use crate::tables::TestTable;
use instrumentation::{Instruments as _, MeasurementCount};
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::run::concepts::group_keys::interface::GroupKeysServicePort as _;
use ryo_operators::run::concepts::row_groups::interface::RowGroupsServicePort;
use ryo_operators::run::concepts::row_groups::schema::{DistinctRows, Groups, Occurrence};
use ryo_replay::{
    Capture, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{RowHit, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;

/// Only the projection order is needed in addition to the restored source.
#[derive(serde::Deserialize)]
struct Selection {
    /// Projected column ordinals.
    selection: Vec<u32>,
}
/// Relevant fragment of the archived invocation.
#[derive(serde::Deserialize)]
struct CaptureInput {
    /// Recorded projection.
    project: Selection,
}

/// Inputs and worker policy restored before timing starts.
pub(crate) struct Projection<G> {
    /// Selected grouping policy.
    service: G,
    /// Restored source.
    table: TestTable,
    /// Projection order.
    columns: Vec<ColumnNumber>,
    /// Source positions.
    rows: Vec<RowNumber>,
    /// Replay instrumentation.
    kit: RecordingKit,
    /// Source cardinality.
    count: MeasurementCount,
}

/// Independent answer in the order of the original recorded output.
#[derive(PartialEq, Eq)]
pub(crate) struct GroupAnswers {
    /// Original positions of new tuples.
    first: Vec<RowNumber>,
    /// Frequencies in encounter order.
    counts: Vec<u64>,
    /// Membership decisions.
    probes: Vec<RowHit>,
}
impl<Owner: ?Sized> Counterexample<Owner> for GroupAnswers {
    fn change(&mut self) -> Result<(), ReplayError> {
        let count = self
            .counts
            .first_mut()
            .ok_or_else(|| fixtures::err("expected a nonempty grouped projection"))?;
        <u64 as Counterexample<Owner>>::change(count)
    }
}
/// Observations from the bulk, incremental and output-field paths.
pub(crate) struct GroupObservations {
    /// Bulk distinct positions.
    bulk: Vec<RowNumber>,
    /// Incremental distinct positions.
    incremental: Vec<RowNumber>,
    /// Distinct positions from output fields.
    emitted: Vec<RowNumber>,
    /// Frequencies in encounter order.
    counts: Vec<u64>,
    /// Membership decisions.
    probes: Vec<RowHit>,
}
/// Match raw input words against the archived answers without using worker hashes.
fn group_reference(
    table: &TestTable,
    columns: &[ColumnNumber],
    rows: &[RowNumber],
    oracle: &Oracle,
) -> Result<GroupAnswers, ReplayError> {
    let mut first = Vec::new();
    let mut counts = vec![0_u64; oracle.rows];
    let mut probes = Vec::new();
    if columns.len() != oracle.columns.len() {
        return Err(fixtures::err(
            "recorded projection width does not match selection",
        ));
    }
    for &row in rows {
        let ordinal = (0..oracle.rows)
            .find(|&index| {
                columns
                    .iter()
                    .zip(&oracle.columns)
                    .all(|(&column, recorded)| {
                        recorded.get(index).copied() == Some(u64::from(table.cell(row, column)))
                    })
            })
            .ok_or_else(|| fixtures::err("input row missing from archived projection"))?;
        let count = counts
            .get_mut(ordinal)
            .ok_or_else(|| fixtures::err("missing aggregate"))?;
        if *count == 0 {
            if first.len() != ordinal {
                return Err(fixtures::err(
                    "archived projection order differs from first occurrence",
                ));
            }
            first.push(row);
            probes.push(RowHit::Miss);
        } else {
            probes.push(RowHit::Hit);
        }
        *count += 1;
    }
    if first.len() != oracle.rows {
        return Err(fixtures::err("archived projection contains an unused key"));
    }
    Ok(GroupAnswers {
        first,
        counts,
        probes,
    })
}

/// Replay grouping directly against the physical source of each captured project.
pub(crate) struct RowGroupsReplay;
impl<G: RowGroupsServicePort + 'static> ReplayCase<RecordingKit, (RecordingKit, G)>
    for RowGroupsReplay
{
    const OPERATION: OperationId = OperationId::new("run.group-keys");
    type Prepared = Projection<G>;
    type Expected = GroupAnswers;
    type Output<'a> = Result<GroupObservations, OperatorFault>;
    fn prepare(
        capture: &Capture,
        (kit, service): (RecordingKit, G),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = fixtures::invocation(capture, true, OperationId::new("run.group-keys"))?;
        let [table]: [TestTable; 1] =
            data.tables.try_into().map_err(|tables: Vec<TestTable>| {
                fixtures::err(format!(
                    "expected one projection source, got {}",
                    tables.len()
                ))
            })?;
        let capture: CaptureInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
        let columns = capture
            .project
            .selection
            .into_iter()
            .map(ColumnNumber::from)
            .collect::<Vec<_>>();
        let size = u32::try_from(usize::from(table.rows())).map_err(fixtures::err)?;
        let rows = (0..size).map(RowNumber::from).collect::<Vec<_>>();
        let count = MeasurementCount {
            name: "rows_in".into(),
            value: u64::from(size).into(),
        };
        let expected = group_reference(&table, &columns, &rows, &data.oracle)?;
        Ok(Preparation {
            prepared: Projection {
                service,
                table,
                columns,
                rows,
                kit,
                count,
            },
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let reader = state.table.reader();
        let mut columns = Vec::with_capacity(state.columns.len());
        for &column in &state.columns {
            columns.push(reader.column(column));
        }
        let projected = state.service.bind_columns(&columns);
        let width = u32::try_from(usize::from(state.table.width()))
            .map_err(|_overflow| OperatorFault::NotRun)?;
        let mut fields = Vec::new();
        for column in 0..width {
            fields.push(reader.column(column.into()));
        }
        state.kit.measure_with_counts(
            "operators.run.group-keys".into(),
            std::slice::from_ref(&state.count),
            || {
                let mut aggregate = Groups::<u64>::default();
                let mut keys = DistinctRows::default();
                let mut field_keys = DistinctRows::default();
                let mut bulk = Vec::new();
                let mut incremental = Vec::new();
                let mut emitted = Vec::new();
                let mut probes = Vec::new();
                for &row in &state.rows {
                    let ordinal = if probes.len().is_multiple_of(2) {
                        projected.position(&mut aggregate, row)
                    } else {
                        projected.position_hashed(&mut aggregate, row, projected.row_hash(row))
                    };
                    *state.service.data(&mut aggregate, ordinal)? += 1;
                    probes.push(
                        projected.membership(&keys, columns.iter().map(|column| column.at(row))),
                    );
                    if projected.first(&mut keys, row) == Occurrence::First {
                        incremental.push(row);
                    }
                    if state.service.first_output_fields(
                        &mut field_keys,
                        &fields,
                        &state.columns,
                        row,
                    ) == Occurrence::First
                    {
                        emitted.push(row);
                    }
                }
                let _kept = projected.first_rows(&mut keys, state.rows.iter().copied(), &mut bulk);
                let counts = aggregate.into_iter().map(|record| record.value).collect();
                Ok(GroupObservations {
                    bulk,
                    incremental,
                    emitted,
                    counts,
                    probes,
                })
            },
        )
    }
    fn verify<'a>(expected: &GroupAnswers, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(answer) => {
                for (name, matched) in [
                    ("bulk-rows", answer.bulk == expected.first),
                    ("incremental-rows", answer.incremental == expected.first),
                    ("field-rows", answer.emitted == expected.first),
                    ("group-counts", answer.counts == expected.counts),
                    ("membership", answer.probes == expected.probes),
                ] {
                    checks.check(
                        name,
                        matched.then_some(()).ok_or_else(|| fixtures::err(name)),
                    );
                }
            }
            Err(fault) => checks.check("group-counts", Err(fixtures::err(fault))),
        }
    }
}
