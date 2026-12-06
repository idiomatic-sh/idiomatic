//! Replay and synthetic growth cases for `row_key`.
use super::row_lookup::capture;
mod workload {
    //! Fixed-width logical rows for grouping-key measurements.

    use ryo_table::CellWord;

    /// Build the input row before the measurement starts.
    pub(super) fn cells<const WIDTH: usize>(words: [u32; WIDTH]) -> [CellWord; WIDTH] {
        words.map(|word| CellWord::from(u64::from(word)))
    }
}
pub(crate) mod elapsed {
    //! Time the complete grouping-key operation with Divan.

    use super::workload;
    use divan::Bencher;
    use rustc_hash::FxHasher;
    use ryo_table::CellWord;
    use ryo_table::row_key::service as row_key;
    use std::borrow::Borrow as _;
    use std::hash::{Hash as _, Hasher as _};
    use std::hint::black_box;

    /// Make, borrow, compare and hash a key for each row.
    pub(crate) fn inline_key_of(bencher: Bencher<'_, '_>, count: u32) {
        let rows: Vec<_> = (0..count)
            .map(|ordinal| workload::cells([ordinal, ordinal + 1]))
            .collect();
        let reference = row_key::from_cells(&workload::cells([0, 1]));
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
}
use ryo_measure::Instruments;
use ryo_replay::{Capture, OperationId, Preparation, ReplayCase, ReplayError};
use ryo_table::{CellWord, InlineKey};
use std::borrow::Borrow;

#[derive(serde::Deserialize)]
struct Fixture {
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
        let data = capture::fixture::<Fixture>(capture)?.row_keys;
        capture::check_count(capture, <Self as ReplayCase<I>>::OPERATION, data.len())?;
        let output = Vec::with_capacity(data.len());
        let words = |raw: Vec<u64>| raw.into_iter().map(CellWord::from).collect::<Vec<_>>();
        let (inputs, expected) = data.into_iter().map(|(i, e)| (words(i), words(e))).unzip();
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
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>) -> Result<(), ReplayError>
    where
        Self::Prepared: 'a,
    {
        if actual
            .iter()
            .map(<InlineKey as Borrow<[CellWord]>>::borrow)
            .eq(expected.iter().map(Vec::as_slice))
        {
            Ok(())
        } else {
            Err(ReplayError::new(
                "grouping key differs from the captured result",
            ))
        }
    }
}
