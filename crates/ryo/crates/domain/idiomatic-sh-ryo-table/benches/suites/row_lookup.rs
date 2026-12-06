//! Replay and synthetic growth cases for `row_lookup`.
pub(super) mod capture {
    include!("../../tests/support/row_lookup/builder.rs");
}
mod workload {
    //! Keys supplied to each index build.

    use ryo_table::row_lookup::service::key_of;
    use ryo_table::{CellWord, IndexKey, RowNumber};

    /// Dense, one-cell key equal to the source row ordinal.
    pub(super) fn ordinal_key(row: RowNumber) -> IndexKey {
        u64::from(u32::from(row)).into()
    }

    /// Two adjacent cell words form an ordered composite key.
    pub(super) fn adjacent_key(ordinal: u32) -> IndexKey {
        key_of(
            [ordinal, ordinal + 1]
                .map(|value| CellWord::from(u64::from(value)))
                .into_iter(),
        )
    }
}
pub(crate) mod elapsed {
    //! Time index construction, borrowed lookups, and buffer return with Divan.

    use super::workload;
    use divan::Bencher;
    use ryo_table::row_lookup::service as row_lookup;
    use ryo_table::{IndexKey, IndexSpare, RowCount};
    use std::hint::black_box;

    /// Build from a row callback and from a prepared batch of keys in the holder's spare.
    pub(crate) fn column_index_build(bencher: Bencher<'_, '_>, count: u32) {
        let mut spare = IndexSpare::default();
        let rows = RowCount::from((0..count).len());
        bencher.bench_local(|| {
            let index = row_lookup::build(
                rows,
                workload::ordinal_key,
                &mut spare,
                &ryo_measure::instruments::service::off(),
            );
            row_lookup::give_back(black_box(index), &mut spare);
            let mut keys = row_lookup::take_keys(&mut spare);
            keys.extend((0..count).map(workload::adjacent_key));
            let batched = row_lookup::from_keys(
                rows,
                keys,
                &mut spare,
                &ryo_measure::instruments::service::off(),
            );
            row_lookup::give_back(black_box(batched), &mut spare);
        });
    }

    /// Borrow each matching posting; Divan releases the input index after the timed closure.
    pub(crate) fn column_index_get(bencher: Bencher<'_, '_>, count: u32) {
        bencher
            .with_inputs(|| {
                let mut spare = IndexSpare::default();
                let index = row_lookup::build(
                    RowCount::from((0..count).len()),
                    workload::ordinal_key,
                    &mut spare,
                    &ryo_measure::instruments::service::off(),
                );
                index
            })
            .bench_local_refs(|index| {
                for ordinal in 0..count {
                    let _observed =
                        black_box(row_lookup::get(index, IndexKey::from(u64::from(ordinal))));
                }
            });
    }
}
use ryo_measure::Instruments;
use ryo_replay::{Capture, OperationId, Preparation, ReplayCase, ReplayError};
use ryo_table::row_lookup::service as index;
use ryo_table::{ColumnIndex, IndexKey, IndexSpare, RowNumber};
use std::collections::BTreeMap;

#[derive(serde::Deserialize)]
struct Fixture {
    index: CapturedIndex,
}
#[derive(serde::Deserialize)]
struct CapturedIndex {
    keys: Vec<u64>,
    keys_capacity: usize,
    fill_capacity: usize,
    order_capacity: usize,
    rows: Vec<usize>,
    probes: Vec<(u64, Vec<u32>)>,
}

impl CapturedIndex {
    fn inputs(&self) -> Result<(Vec<IndexKey>, IndexSpare), ReplayError> {
        if self.fill_capacity != 0
            || self.order_capacity != 0
            || self.keys_capacity < self.keys.len()
        {
            return Err(ReplayError::new("expected the captured cold worker state"));
        }
        let mut keys = Vec::with_capacity(self.keys_capacity);
        keys.extend(self.keys.iter().copied().map(IndexKey::from));
        Ok((keys, IndexSpare::default()))
    }
}

/// Rebuild the captured column index.
pub(crate) struct FromKeysReplay;

impl<I: Instruments> ReplayCase<I> for FromKeysReplay {
    const OPERATION: OperationId = OperationId::new("table.row_lookup.build");
    type Prepared = (Vec<IndexKey>, IndexSpare, I);
    type Expected = BTreeMap<IndexKey, Vec<RowNumber>>;
    type Output<'a> = ColumnIndex;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = capture::fixture::<Fixture>(capture)?.index;
        capture::check_count(capture, <Self as ReplayCase<I>>::OPERATION, 1)?;
        let (keys, spare) = data.inputs()?;
        let mut expected = BTreeMap::<IndexKey, Vec<RowNumber>>::new();
        if data.rows.len() != keys.len() {
            return Err(ReplayError::new("posting count does not match the capture"));
        }
        for &row in &data.rows {
            let key = *keys
                .get(row)
                .ok_or_else(|| ReplayError::new("reference posting out of range"))?;
            expected.entry(key).or_default().push(
                u32::try_from(row)
                    .map_err(|e| ReplayError::new(e.to_string()))?
                    .into(),
            );
        }
        Ok(Preparation {
            prepared: (keys, spare, kit),
            expected,
        })
    }
    fn run((keys, spare, kit): &mut Self::Prepared) -> ColumnIndex {
        index::from_keys(keys.len().into(), std::mem::take(keys), spare, kit)
    }
    fn verify<'a>(expected: &Self::Expected, actual: ColumnIndex) -> Result<(), ReplayError>
    where
        Self::Prepared: 'a,
    {
        if expected
            .iter()
            .all(|(&key, rows)| index::get(&actual, key).0 == rows.as_slice())
        {
            Ok(())
        } else {
            Err(ReplayError::new(
                "posting list differs from the reference index",
            ))
        }
    }
}

/// Borrow the posting lists queried in the reference run.
pub(crate) struct GetReplay;
impl<I: Instruments> ReplayCase<I> for GetReplay {
    const OPERATION: OperationId = OperationId::new("table.row_lookup.get");
    type Prepared = (ColumnIndex, Vec<IndexKey>, Vec<&'static [RowNumber]>);
    type Expected = Vec<Vec<RowNumber>>;
    type Output<'a> = Vec<&'a [RowNumber]>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = capture::fixture::<Fixture>(capture)?.index;
        capture::check_count(
            capture,
            <Self as ReplayCase<I>>::OPERATION,
            data.probes.len(),
        )?;
        let (keys, mut spare) = data.inputs()?;
        let index = index::from_keys(keys.len().into(), keys, &mut spare, &kit);
        let (probes, expected): (Vec<_>, Vec<_>) = data
            .probes
            .into_iter()
            .map(|(k, rows)| {
                (
                    IndexKey::from(k),
                    rows.into_iter().map(RowNumber::from).collect::<Vec<_>>(),
                )
            })
            .unzip();
        let replies = Vec::with_capacity(probes.len());
        Ok(Preparation {
            prepared: (index, probes, replies),
            expected,
        })
    }
    fn run<'a>((index, keys, empty): &'a mut Self::Prepared) -> Self::Output<'a> {
        let mut replies: Vec<&'a [RowNumber]> = std::mem::take(empty);
        replies.extend(keys.iter().map(|&key| index::get(index, key).0));
        replies
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>) -> Result<(), ReplayError>
    where
        Self::Prepared: 'a,
    {
        if actual
            .iter()
            .copied()
            .eq(expected.iter().map(Vec::as_slice))
        {
            Ok(())
        } else {
            Err(ReplayError::new("probed rows differ from recorded replies"))
        }
    }
}
