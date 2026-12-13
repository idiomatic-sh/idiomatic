//! Replay and synthetic growth cases for `row_key`.

use super::row_lookup::{check_count, fixture};
use divan::Bencher;
use instrumentation::Instruments;
use rustc_hash::FxHasher;
use ryo_replay::{Capture, OperationId, Preparation, ReplayCase, ReplayError};
use ryo_table::row_key::service as row_key;
use ryo_table::{CellWord, InlineKey};
use std::borrow::Borrow;
use std::hash::{Hash as _, Hasher as _};
use std::hint::black_box;

/// Build the input row before the measurement starts.
fn cells<const WIDTH: usize>(words: [u32; WIDTH]) -> [CellWord; WIDTH] {
    words.map(|word| CellWord::from(u64::from(word)))
}

/// Make, borrow, compare and hash a key for each row.
pub(crate) fn inline_key_of(bencher: Bencher<'_, '_>, count: u32) {
    let rows: Vec<_> = (0..count)
        .map(|ordinal| cells([ordinal, ordinal + 1]))
        .collect();
    let reference = row_key::from_cells(&cells([0, 1]));
    bencher.bench_local(|| {
        let mut hash = FxHasher::default();
        for row in &rows {
            let key = row_key::from_cells(black_box(row));
            let _: &[CellWord] = black_box(key.borrow());
            let _observed = black_box(key == reference);
            key.hash(&mut hash);
        }
        hash.finish()
    });
}

/// Grouping keys recorded while processing Django.
#[derive(serde::Deserialize)]
struct Fixture {
    /// Input cell words and the corresponding reference key words.
    row_keys: Vec<(Vec<u64>, Vec<u64>)>,
}

/// Rebuild the grouping keys observed by the engine.
pub(crate) struct FromCellsReplay;
impl<I: Instruments> ReplayCase<I> for FromCellsReplay {
    const OPERATION: OperationId = OperationId::new("table.row_key.from_cells");
    type Prepared = (Vec<Vec<CellWord>>, Vec<InlineKey>);
    type Expected = Vec<Vec<CellWord>>;
    type Output<'a> = &'a [InlineKey];
    fn prepare(
        capture: &Capture,
        _kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = fixture::<Fixture>(capture)?.row_keys;
        check_count(capture, <Self as ReplayCase<I>>::OPERATION, data.len())?;
        let output = Vec::with_capacity(data.len());
        let words = |raw: Vec<u64>| raw.into_iter().map(CellWord::from).collect::<Vec<_>>();
        let (inputs, expected) = data
            .into_iter()
            .map(|(input, expected)| (words(input), words(expected)))
            .unzip();
        Ok(Preparation {
            prepared: (inputs, output),
            expected,
        })
    }
    fn run((inputs, keys): &mut Self::Prepared) -> Self::Output<'_> {
        keys.extend(
            inputs
                .iter()
                .map(|cells| ryo_table::row_key::service::from_cells(cells)),
        );
        keys
    }
    fn verify<'a>(
        expected: &Self::Expected,
        actual: Self::Output<'a>,
        checks: &mut ryo_replay::OracleChecks,
    ) where
        Self::Prepared: 'a,
    {
        checks.check(
            "key-widths",
            (actual
                .iter()
                .map(|key| <InlineKey as Borrow<[CellWord]>>::borrow(key).len())
                .eq(expected.iter().map(Vec::len)))
            .then_some(())
            .ok_or_else(|| ReplayError::new("grouping key widths differ from the capture")),
        );
        checks.check(
            "ordered-cells",
            (actual
                .iter()
                .map(<InlineKey as Borrow<[CellWord]>>::borrow)
                .eq(expected.iter().map(Vec::as_slice)))
            .then_some(())
            .ok_or_else(|| ReplayError::new("grouping key cells differ from the captured results")),
        );
    }
}

/// Group all recorded keys matching the first multi-column width in this capture.
pub(crate) struct FirstRowsReplay;
impl ReplayCase<ryo_replay::RecordingKit> for FirstRowsReplay {
    const OPERATION: OperationId = OperationId::new("table.row_key.first_rows");
    type Prepared = (
        row_key::RowGrouping<ryo_replay::ComponentKit>,
        usize,
        Vec<Vec<CellWord>>,
        Vec<ryo_table::RowNumber>,
        Vec<ryo_table::RowNumber>,
    );
    type Expected = Vec<u32>;
    type Output<'a> = (&'a [ryo_table::RowNumber], bool);
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_count(capture, Self::OPERATION, 1)?;
        let keys = fixture::<Fixture>(capture)?.row_keys;
        let width = keys
            .iter()
            .map(|(input, _)| input.len())
            .find(|&n| n > 1)
            .ok_or_else(|| ReplayError::new("no composite row keys"))?;
        let mut seen = std::collections::BTreeSet::new();
        let mut expected = Vec::new();
        let mut data = Vec::new();
        for (row, (input, reference)) in
            (0_u32..).zip(keys.into_iter().filter(|(input, _)| input.len() == width))
        {
            if reference.len() != width {
                return Err(ReplayError::new("wrong reference width"));
            }
            if seen.insert(reference) {
                expected.push(row);
            }
            data.push(input.into_iter().map(CellWord::from).collect());
        }
        Ok(Preparation {
            prepared: (
                row_key::RowGrouping::new(kit.at_point("table.row_key.first_rows")),
                width,
                data,
                Vec::new(),
                Vec::new(),
            ),
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let (grouping, width, keys, order, kept) = state;
        let valid = std::cell::Cell::new(true);
        grouping.first_rows(
            (*width).into(),
            keys.len().into(),
            |col, row| {
                keys.get(usize::try_from(u32::from(row)).unwrap_or(usize::MAX))
                    .and_then(|cells| {
                        cells.get(usize::try_from(u32::from(col)).unwrap_or(usize::MAX))
                    })
                    .copied()
                    .unwrap_or_else(|| {
                        valid.set(false);
                        CellWord::from(u64::MAX)
                    })
            },
            order,
            kept,
        );
        (kept, valid.get())
    }
    fn verify<'a>(
        expected: &Self::Expected,
        actual: Self::Output<'a>,
        checks: &mut ryo_replay::OracleChecks,
    ) where
        Self::Prepared: 'a,
    {
        let (actual, valid) = actual;
        checks.check(
            "in-range-access",
            valid
                .then_some(())
                .ok_or_else(|| ReplayError::new("invalid key coordinate")),
        );
        checks.check(
            "distinct-count",
            (actual.len() == expected.len())
                .then_some(())
                .ok_or_else(|| ReplayError::new("wrong distinct count")),
        );
        checks.check(
            "ordered-first-rows",
            actual
                .iter()
                .copied()
                .map(u32::from)
                .eq(expected.iter().copied())
                .then_some(())
                .ok_or_else(|| ReplayError::new("wrong retained rows")),
        );
    }
}

impl ryo_replay::Counterexample<FromCellsReplay> for CellWord {
    fn change(&mut self) -> Result<(), ReplayError> {
        *self = (u64::from(*self) ^ 1).into();
        Ok(())
    }
}
