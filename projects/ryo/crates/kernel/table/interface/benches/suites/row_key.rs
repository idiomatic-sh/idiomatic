//! Replay and synthetic growth cases for `row_key`.

use super::row_lookup;
use divan::Bencher;
use instrumentation::{Instruments, Off};
use rustc_hash::FxHasher;
use ryo_replay::{
    Capture, ComponentKit, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit,
    ReplayCase, ReplayError,
};
use ryo_table::row_key::interface::RowKeyServicePort as _;
use ryo_table::row_key::types::InlineKey;
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::types::{CellWord, RowNumber};
use std::borrow::Borrow;
use std::cell::Cell;
use std::collections::BTreeSet;
use std::hash::{Hash as _, Hasher as _};
use std::hint;

/// Build the input row before the measurement starts.
fn cells<const WIDTH: usize>(words: [u32; WIDTH]) -> [CellWord; WIDTH] {
    words.map(|word| CellWord::from(u64::from(word)))
}

/// Make, borrow, compare and hash a key for each row.
pub(crate) fn inline_key_of(bencher: Bencher<'_, '_>, count: u32) {
    let rows: Vec<_> = (0..count)
        .map(|ordinal| cells([ordinal, ordinal + 1]))
        .collect();
    let reference = InlineKey::from(cells([0, 1]).as_slice());
    bencher.bench_local(|| {
        let mut hash = FxHasher::default();
        for row in &rows {
            let key = InlineKey::from(hint::black_box(row.as_slice()));
            let _: &[CellWord] = hint::black_box(key.borrow());
            let _observed = hint::black_box(key == reference);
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
        let data = row_lookup::fixture::<Fixture>(capture)?.row_keys;
        row_lookup::check_count(capture, <Self as ReplayCase<I>>::OPERATION, data.len())?;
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
        keys.extend(inputs.iter().map(|cells| InlineKey::from(cells.as_slice())));
        keys
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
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
impl ReplayCase<RecordingKit> for FirstRowsReplay {
    const OPERATION: OperationId = OperationId::new("table.row_key.first_rows");
    type Prepared = (
        ComponentKit,
        usize,
        Vec<Vec<CellWord>>,
        ryo_table::table::types::RowBuffer,
        ryo_table::table::types::RowBuffer,
    );
    type Expected = Vec<u32>;
    type Output<'a> = (&'a [RowNumber], bool);
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        row_lookup::check_count(capture, Self::OPERATION, 1)?;
        let keys = row_lookup::fixture::<Fixture>(capture)?.row_keys;
        let width = keys
            .iter()
            .map(|(input, _)| input.len())
            .find(|&n| n > 1)
            .ok_or_else(|| ReplayError::new("no composite row keys"))?;
        let mut seen = BTreeSet::new();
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
                kit.at_point("table.row_key.first_rows"),
                width,
                data,
                ryo_table::table::types::RowBuffer::default(),
                ryo_table::table::types::RowBuffer::default(),
            ),
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let (grouping, width, keys, order, kept) = state;
        let keys = keys.as_slice();
        let grouping = ryo_table::factory::new(
            Off,
            ryo_table::row_key::factory::new(grouping.clone()),
            ryo_table::row_lookup::factory::new(Off, IndexSpare::default()),
        )
        .row_key();
        let valid = Cell::new(true);
        let status = &valid;
        let columns = (0..*width).map(|column| {
            keys.iter().map(move |cells| {
                cells.get(column).copied().unwrap_or_else(|| {
                    status.set(false);
                    CellWord::from(u64::MAX)
                })
            })
        });
        let count = grouping.first_rows(columns, keys.len().into(), order, kept);
        (kept, valid.get() && usize::from(count) == kept.len())
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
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

impl Counterexample<FromCellsReplay> for CellWord {
    fn change(&mut self) -> Result<(), ReplayError> {
        *self = (u64::from(*self) ^ 1).into();
        Ok(())
    }
}
