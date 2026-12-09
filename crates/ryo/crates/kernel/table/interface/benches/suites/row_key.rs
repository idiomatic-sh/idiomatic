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
