//! Replay and synthetic growth cases for `row_lookup`.

use divan::Bencher;
use instrumentation::{Instruments, Off};
use ryo_replay::{Counterexample, OracleChecks, Preparation, ReplayCase};
use ryo_table::row_lookup::interface::{FilePostingsServicePort as _, RowLookupServicePort};
use ryo_table::row_lookup::types::{ColumnIndex, IndexKey, IndexSpare};
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::types::{CellWord, RowNumber};
use std::collections::BTreeMap;
use std::hint;

// All four replays and the contract tests share this Django index decoder.
include!("../../tests/support/row_lookup/factory.rs");

/// Dense, one-cell key equal to the source row ordinal.
fn ordinal_key(row: u32) -> IndexKey {
    u64::from(row).into()
}

/// Two adjacent cell words form an ordered composite key.
fn adjacent_key(service: &impl RowLookupServicePort, ordinal: u32) -> IndexKey {
    service.key_of(
        [ordinal, ordinal + 1]
            .map(|value| CellWord::from(u64::from(value)))
            .into_iter(),
    )
}

/// Build dense and composite postings from generated keys using one worker’s spare.
pub(crate) fn column_index_build(bencher: Bencher<'_, '_>, count: u32) {
    measure_build(
        bencher,
        count,
        ryo_table::row_lookup::factory::new(Off, IndexSpare::empty()),
    );
}

/// Time a worker build and a file-scoped build with distinct retained storage.
fn measure_build<L>(bencher: Bencher<'_, '_>, count: u32, mut indexes: L)
where
    L: RowLookupServicePort,
{
    let lookup = indexes.clone();
    let mut buffers = IndexSpare::empty();
    bencher.bench_local(|| {
        let index = indexes.build((0..count).map(ordinal_key));
        let _retained_after_black_box = indexes.give_back(hint::black_box(index));
        let mut file = L::File::from((&indexes, &mut buffers));
        let batched = file.build((0..count).map(|ordinal| adjacent_key(&lookup, ordinal)));
        let _batched_capacity = file.give_back(hint::black_box(batched));
    });
}

/// Borrow each matching posting; Divan releases the input index after the timed closure.
pub(crate) fn column_index_get(bencher: Bencher<'_, '_>, count: u32) {
    let mut indexes = ryo_table::row_lookup::factory::new(Off, IndexSpare::empty());
    let lookup = indexes.clone();
    bencher
        .with_inputs(|| indexes.build((0..count).map(ordinal_key)))
        .bench_local_refs(|index| {
            for ordinal in 0..count {
                let _observed =
                    hint::black_box(lookup.get(index, IndexKey::from(u64::from(ordinal))));
            }
        });
}

/// Captured index construction and queries from the Django run.
#[derive(serde::Deserialize)]
struct Fixture {
    /// The indexed call and the lookups made against it.
    index: CapturedIndex,
}

/// Inputs, scratch capacities, and answers observed at the index boundary.
#[derive(serde::Deserialize)]
struct CapturedIndex {
    /// Keys passed to the index builder in input order.
    keys: Vec<u64>,
    /// Capacity of the input key vector at the captured build.
    keys_capacity: usize,
    /// Capacity of the worker’s fill buffer before the build.
    fill_capacity: usize,
    /// Capacity of the worker’s order buffer before the build.
    order_capacity: usize,
    /// Row ordinals returned for the recorded key groups.
    rows: Vec<usize>,
    /// Query keys and the posting lists the reference returned.
    probes: Vec<(u64, Vec<u32>)>,
}

impl CapturedIndex {
    /// Restore the recorded key vector and check that the worker scratch was cold.
    fn inputs(&self) -> Result<(Vec<IndexKey>, IndexSpare), ReplayError> {
        if self.fill_capacity != 0
            || self.order_capacity != 0
            || self.keys_capacity < self.keys.len()
        {
            return Err(ReplayError::new("expected the captured cold worker state"));
        }
        let mut keys = Vec::with_capacity(self.keys_capacity);
        keys.extend(self.keys.iter().copied().map(IndexKey::from));
        Ok((keys, IndexSpare::empty()))
    }
}

/// Rebuild the captured column index.
pub(crate) struct BuildReplay;

impl<I: Instruments> ReplayCase<I> for BuildReplay {
    const OPERATION: OperationId = OperationId::new("table.row_lookup.build");
    type Prepared = (Vec<IndexKey>, IndexSpare, I);
    type Expected = BTreeMap<IndexKey, Vec<RowNumber>>;
    type Output<'a> = ColumnIndex;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = fixture::<Fixture>(capture)?.index;
        check_count(capture, <Self as ReplayCase<I>>::OPERATION, 1)?;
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
                    .map_err(|error| ReplayError::new(error.to_string()))?
                    .into(),
            );
        }
        Ok(Preparation {
            prepared: (keys, spare, kit),
            expected,
        })
    }
    fn run((keys, spare, kit): &mut Self::Prepared) -> ColumnIndex {
        ryo_table::factory::new(
            Off,
            ryo_table::row_key::factory::new(Off),
            ryo_table::row_lookup::factory::new(
                kit.clone(),
                std::mem::replace(spare, IndexSpare::empty()),
            ),
        )
        .row_lookup()
        .build(std::mem::take(keys).into_iter())
    }
    fn verify<'a>(expected: &Self::Expected, actual: ColumnIndex, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let lookup = ryo_table::row_lookup::factory::new(Off, IndexSpare::empty());
        checks.check(
            "posting-counts",
            (expected
                .iter()
                .all(|(&key, rows)| lookup.get(&actual, key).0.len() == rows.len()))
            .then_some(())
            .ok_or_else(|| ReplayError::new("posting counts differ from the reference index")),
        );
        checks.check(
            "ordered-postings",
            (expected
                .iter()
                .all(|(&key, rows)| lookup.get(&actual, key).0 == rows.as_slice()))
            .then_some(())
            .ok_or_else(|| ReplayError::new("ordered postings differ from the reference index")),
        );
    }
}

/// Borrow the posting lists queried in the reference run.
pub(crate) struct GetReplay;
impl<I: Instruments> ReplayCase<I> for GetReplay {
    const OPERATION: OperationId = OperationId::new("table.row_lookup.get");
    type Prepared = (I, ColumnIndex, Vec<IndexKey>, Vec<&'static [RowNumber]>);
    type Expected = Vec<Vec<RowNumber>>;
    type Output<'a> = Vec<&'a [RowNumber]>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = fixture::<Fixture>(capture)?.index;
        check_count(
            capture,
            <Self as ReplayCase<I>>::OPERATION,
            data.probes.len(),
        )?;
        let (keys, spare) = data.inputs()?;
        let mut indexes = ryo_table::row_lookup::factory::new(kit.clone(), spare);
        let index = indexes.build(keys.into_iter());
        let (probes, expected): (Vec<_>, Vec<_>) = data
            .probes
            .into_iter()
            .map(|(key, rows)| {
                (
                    IndexKey::from(key),
                    rows.into_iter().map(RowNumber::from).collect::<Vec<_>>(),
                )
            })
            .unzip();
        let replies = Vec::with_capacity(probes.len());
        Ok(Preparation {
            prepared: (kit, index, probes, replies),
            expected,
        })
    }
    fn run<'a>((kit, index, keys, empty): &'a mut Self::Prepared) -> Self::Output<'a> {
        let mut replies: Vec<&'a [RowNumber]> = std::mem::take(empty);
        let lookup = ryo_table::row_lookup::factory::new(kit.clone(), IndexSpare::empty());
        replies.extend(keys.iter().map(|&key| lookup.get(index, key).0));
        replies
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "reply-lengths",
            (actual
                .iter()
                .map(|rows| rows.len())
                .eq(expected.iter().map(Vec::len)))
            .then_some(())
            .ok_or_else(|| ReplayError::new("posting reply lengths differ from recorded replies")),
        );
        checks.check(
            "ordered-replies",
            (actual
                .iter()
                .copied()
                .eq(expected.iter().map(Vec::as_slice)))
            .then_some(())
            .ok_or_else(|| ReplayError::new("probed rows differ from recorded replies")),
        );
    }
}

impl Counterexample<BuildReplay> for RowNumber {
    fn change(&mut self) -> Result<(), ReplayError> {
        *self = (u32::from(*self) ^ 1).into();
        Ok(())
    }
}

impl Counterexample<GetReplay> for RowNumber {
    fn change(&mut self) -> Result<(), ReplayError> {
        *self = (u32::from(*self) ^ 1).into();
        Ok(())
    }
}
