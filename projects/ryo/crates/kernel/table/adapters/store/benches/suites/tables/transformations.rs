//! Independently verified store transformations over captured rows.
use super::{MeasuredStore, MeasuredTable, captured_table, source_rows, verify_rows};
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use ryo_table::{
    CellKind, CellWord, ColumnNumber, Count, RowNumber, Shape, ShapeColumn, StoreFactory as _,
    StoredRead as _, TableFill as _, Tables as _, WorkerShare,
};

/// Drop duplicate rows, checking the first occurrence order, including all-distinct inputs.
pub(crate) struct DistinctReplay;
impl ReplayCase<RecordingKit> for DistinctReplay {
    const OPERATION: OperationId = OperationId::new("store.tables.distinct");
    type Prepared = (MeasuredStore, Option<MeasuredTable>);
    type Expected = Vec<u64>;
    type Output<'a> = Option<(&'a MeasuredStore, MeasuredTable)>;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let source = captured_table(
            capture,
            Self::OPERATION,
            kit.at_point("store.tables.distinct"),
        )?;
        let mut seen = std::collections::BTreeSet::new();
        let mut expected = source.expected;
        expected.retain(|key| seen.insert(*key));
        let (store, table) = source.prepared;
        Ok(Preparation {
            prepared: (store, Some(table)),
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let table = state.0.distinct(state.1.take()?);
        Some((&state.0, table))
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let reader = actual.as_ref().map(|(store, table)| store.read(table));
        verify_rows(expected, reader.as_ref(), checks);
    }
}

/// Encode captured numeric keys as file-local node ordinals and exercise lazy provider translation.
pub(crate) struct TranslateReplay;
impl ReplayCase<RecordingKit> for TranslateReplay {
    const OPERATION: OperationId = OperationId::new("store.reader.translate");
    type Prepared = (MeasuredStore, MeasuredTable);
    type Expected = Vec<u64>;
    type Output<'a> = [Vec<u64>; 2];
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (factory, keys) = source_rows(
            capture,
            Self::OPERATION,
            kit.at_point("store.reader.translate"),
        )?;
        let mut store = factory.worker(WorkerShare(Count::from(1)));
        let shape = Shape::from(vec![ShapeColumn {
            name: "node".to_owned().into(),
            kind: CellKind::Node,
        }]);
        let step = store.prepare(&shape);
        let mut filler = store.write_filled(&step);
        let column = keys
            .iter()
            .map(|&key| {
                u32::try_from(key)
                    .map(|id| CellWord::from((1_u64 << 32_u32) | u64::from(id)))
                    .map_err(|err| ReplayError::new(err.to_string()))
            })
            .collect::<Result<_, _>>()?;
        filler.column(column);
        let slot = store
            .filled(filler)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let table = store.bound(&slot);
        Ok(Preparation {
            prepared: (store, table),
            expected: keys,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let reader = state.0.read(&state.1);
        std::array::from_fn(|_| {
            (0_u32..)
                .take(usize::from(reader.rows()))
                .map(|row| u64::from(reader.cell(RowNumber::from(row), ColumnNumber::from(0))))
                .collect()
        })
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        for (label, values) in ["initial-ordinals", "cached-ordinals"]
            .into_iter()
            .zip(actual)
        {
            checks.check(
                label,
                (values == *expected)
                    .then_some(())
                    .ok_or_else(|| ReplayError::new("file half leaked or node ordinals changed")),
            );
        }
    }
}
