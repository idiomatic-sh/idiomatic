//! Replay the selected reader against an independently recorded source table.
use crate::builder::Work;
use crate::fixtures::{self, CapturedTable};
use crate::tables::{Store, TestTable};
use crate::test_operations;
use instrumentation::Off;
use ryo_operators::fact_reader::interface::FactReaderServicePort as _;
use ryo_operators::fact_reader::types::FactSource;
use ryo_operators::fact_selection;
use ryo_operators::fact_selection::interface::FactSelectionServicePort;
use ryo_operators::frame_owner;
use ryo_operators::frame_owner::interface::FrameOwnerServicePort;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::run::interface::RunServicePort;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError, Suite,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::cell::OnceCell;
use std::path::Path;
/// The saved source-matches worker preserves its entire input before appending a span.
/// Use that independent output prefix to check the provider's first relation loan.
pub(crate) fn fact_replay(suite: &mut Suite, directory: &Path) -> Result<(), ReplayError> {
    suite.run_with::<FactSelectionReplay, _>(
        &Capture::manifest(&directory.join("source-matches")),
        |kit| {
            let frame = frame_owner::factory::new(Store::<false>::default(), Off);
            (
                frame,
                fact_selection::factory::new(kit.at_point("operators.fill")),
                test_operations::workload(OperatorName::SourceMatches, 6, Off),
            )
        },
    )
}
/// Source words restored from the original physical input.
#[derive(serde::Deserialize)]
struct SourceTable {
    /// The operator has one file relation.
    tables: [CapturedTable; 1],
}
/// Every original output row ends with the operator's generated span.
#[derive(serde::Deserialize)]
struct MatchedRows {
    /// Original source names followed by the generated output column.
    names: Vec<String>,
    /// Captured storage kinds in the same order.
    kinds: Vec<String>,
    /// Prefixes in the original provider order.
    rows: Vec<Vec<u64>>,
}
/// Open the worker-selected relation reader with a fresh frame and empty loan slot.
struct FactSelectionReplay;
impl<
    Q: FactSelectionServicePort<Kit = ComponentKit> + 'static,
    F: FrameOwnerServicePort<Store = Store, Kit = Off> + 'static,
    T: TreeReadServicePort,
    W: InternServicePort,
    D: RunServicePort<Store> + 'static,
> ReplayCase<RecordingKit, (F, Q, Result<Work<T, W, D>, OperatorFault>)> for FactSelectionReplay
{
    const OPERATION: OperationId = OperationId::new("provider.read-fact");
    type Prepared = (F, Q, Work<T, W, D>, Shape, OnceCell<TestTable>);
    type Expected = Vec<Vec<u64>>;
    type Output<'a>
        = Result<<Store as WorkerTablesServicePort>::Reader<'a>, OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        (frame, selection, work): (F, Q, Result<Work<T, W, D>, OperatorFault>),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let SourceTable { tables: [input] } =
            serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
        let MatchedRows {
            mut names,
            mut kinds,
            mut rows,
        } = serde_json::from_slice(capture.file("expected.capture")?).map_err(fixtures::err)?;
        let operation = <Self as ReplayCase<
            RecordingKit,
            (F, Q, Result<Work<T, W, D>, OperatorFault>),
        >>::OPERATION;
        let mut work = work.map_err(fixtures::err)?;
        let [source] = work.input.tables.as_slice() else {
            return Err(fixtures::err("source matches requires exactly one source"));
        };
        if input.rows != usize::from(source.rows()) || rows.len() != input.rows {
            return Err(fixtures::err(
                "workload, source and expected row counts differ",
            ));
        }
        if capture.operation_count(operation)? != 1
            || names.pop().as_deref() != Some("output")
            || kinds.pop().as_deref() != Some("Span")
            || names != input.names
            || kinds != input.kinds
            || input.names.is_empty()
            || rows.iter().any(|row| row.len() != input.names.len() + 1)
        {
            return Err(fixtures::err("expected one appended span per provider row"));
        }
        for row in &mut rows {
            let _span = row.pop();
        }
        let (shape, table) = input.to_table()?;
        work.input.tables = vec![table];
        Ok(Preparation {
            prepared: (frame, selection, work, shape, OnceCell::new()),
            expected: rows,
        })
    }
    fn run((frame, selection, work, shape, slot): &mut Self::Prepared) -> Self::Output<'_> {
        // Repeating the prepared case must issue a fresh first demand.
        drop(slot.take());
        frame.ended();
        Q::Session::from((
            &*selection,
            frame.lend(),
            &mut work.input,
            &mut work.context,
        ))
        .read_fact(
            FactSource {
                program: &work.plan,
                relation: 0.into(),
                shape,
            },
            slot,
        )
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "ordered-source-words",
            actual.map_err(fixtures::err).and_then(|reader| {
                if usize::from(reader.rows()) != expected.len() {
                    return Err(fixtures::err("fact row count differs"));
                }
                for (row, values) in expected.iter().enumerate() {
                    let row = u32::try_from(row).map_err(fixtures::err)?;
                    if usize::from(reader.width()) != values.len() {
                        return Err(fixtures::err("fact width differs"));
                    }
                    for (column, word) in values.iter().enumerate() {
                        let column = u32::try_from(column).map_err(fixtures::err)?;
                        if u64::from(reader.cell(row.into(), column.into())) != *word {
                            return Err(fixtures::err("provider returned different source words"));
                        }
                    }
                }
                Ok(())
            }),
        );
    }
}
