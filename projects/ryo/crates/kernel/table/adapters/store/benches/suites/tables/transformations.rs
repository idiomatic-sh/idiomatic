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

/// Exercise the allocated answer writer by publishing the captured key and its one-based row.
pub(crate) struct AnswersReplay;
impl ReplayCase<RecordingKit> for AnswersReplay {
    const OPERATION: OperationId = OperationId::new("store.tables.answers");
    type Prepared = (MeasuredStore, ryo_store::PreparedShape, Vec<u64>);
    type Expected = Vec<u64>;
    type Output<'a> = ryo_store::AnswerRows;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (factory, keys) = source_rows(
            capture,
            Self::OPERATION,
            kit.at_point("store.tables.answers"),
        )?;
        let mut store = factory.worker(WorkerShare(Count::from(1)));
        let step = store.prepare(&super::file_word_shape());
        Ok(Preparation {
            expected: keys.clone(),
            prepared: (store, step, keys),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        use ryo_table::{AnswerLocation, AnswerWrite as _, Half, RowCount};
        let mut writer = state
            .0
            .write_answers(&state.1, RowCount::from(state.2.len()));
        for (line, &key) in (1_u32..).zip(&state.2) {
            writer.answer(
                Box::new([CellWord::from(1_u64), CellWord::from(key)]),
                AnswerLocation {
                    line: Half::from(line),
                    column: Half::from(2_u32),
                },
            );
        }
        writer.finish()
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "answer-shape",
            (actual.width() == Count::from(4)
                && [0_u32, 1, 2, 3].map(|column| actual.kind(ColumnNumber::from(column)))
                    == [
                        CellKind::File,
                        CellKind::Number,
                        CellKind::Number,
                        CellKind::Number,
                    ])
            .then_some(())
            .ok_or_else(|| ReplayError::new("answer columns differ")),
        );
        let matches = usize::from(actual.rows()) == expected.len()
            && expected.iter().zip(0_u32..).all(|(&key, row)| {
                [0_u32, 1, 2, 3].map(|column| {
                    u64::from(actual.cell(RowNumber::from(row), ColumnNumber::from(column)))
                }) == [1, key, u64::from(row) + 1, 2]
            });
        checks.check(
            "located-rows",
            matches
                .then_some(())
                .ok_or_else(|| ReplayError::new("located answer contents differ")),
        );
    }
}
