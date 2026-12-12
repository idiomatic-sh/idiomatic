//! Replay and synthetic growth workloads for `column_pool`.

use divan::Bencher;
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_store::ColumnPoolService;
use ryo_store::column_pool::interface::ColumnPool as _;
use ryo_table::{Count, RowCount, WorkerShare};
use std::hint::black_box;

/// Magic prefix guarding `RYOREPL1` capture payloads.
const MAGIC: &[u8; 8] = b"RYOREPL1";

/// Captured schema column widths and index row counts from a real build-139 corpus run.
#[derive(serde::Deserialize)]
struct PoolFixture {
    /// Captured index row data providing real row lengths.
    index: PoolIndex,
    /// Captured schemas providing real column widths.
    columns: Vec<(Vec<String>, Vec<usize>, String, u32)>,
}

/// Subset of the captured index record needed by the pool replay.
#[derive(serde::Deserialize)]
struct PoolIndex {
    /// Captured keys whose length determines real row count.
    keys: Vec<u64>,
}

/// Decodes a `RYOREPL1` structured capture payload from `capture`.
pub(crate) fn decode_capture<T>(capture: &Capture) -> Result<T, ReplayError>
where
    T: serde::de::DeserializeOwned,
{
    let bytes = capture.file("capture.bin")?;
    let body = bytes
        .strip_prefix(MAGIC)
        .ok_or_else(|| ReplayError::new("capture payload missing RYOREPL1 magic"))?;
    serde_json::from_slice(body)
        .map_err(|error| ReplayError::new(format!("invalid capture payload: {error}")))
}

/// Checks that the declared manifest operation count matches the decoded workload count.
pub(crate) fn check_operation_count(
    capture: &Capture,
    operation: OperationId,
    actual: usize,
) -> Result<(), ReplayError> {
    let expected = capture.operation_count(operation)?;
    let observed = u64::try_from(actual).map_err(|error| ReplayError::new(error.to_string()))?;
    if expected != observed {
        return Err(ReplayError::new(format!(
            "operation expected {expected} calls, capture decoded {observed}"
        )));
    }
    Ok(())
}

/// Prepared state for one `ColumnPoolReplay` iteration.
pub(crate) struct PoolPrepared<I> {
    /// Configured `ColumnPoolService` bound to the replay's measuring adapter.
    pool: ColumnPoolService<I>,
    /// Real column widths captured from the corpus run.
    widths: Vec<Count>,
    /// Real row count captured from the corpus run.
    rows: RowCount,
}

/// Replay `ColumnPoolService` `list` -> `take` -> `give` across captured corpus schemas.
pub(crate) struct ColumnPoolReplay;

impl<I: Instruments> ReplayCase<I> for ColumnPoolReplay {
    const OPERATION: OperationId = OperationId::new("store.column_pool.round");
    type Prepared = PoolPrepared<I>;
    type Expected = usize;
    type Output<'a> = usize;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture: PoolFixture = decode_capture(capture)?;
        check_operation_count(
            capture,
            <Self as ReplayCase<I>>::OPERATION,
            fixture.columns.len(),
        )?;
        let widths: Vec<Count> = fixture
            .columns
            .iter()
            .map(|(names, _, _, _)| Count::from(names.len()))
            .collect();
        let expected = widths.len();
        let rows = RowCount::from(fixture.index.keys.len());
        Ok(Preparation {
            prepared: PoolPrepared {
                pool: ColumnPoolService::new(kit),
                widths,
                rows,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let pool = state.pool.clone();
        let widths = &state.widths;
        let rows = state.rows;
        std::thread::scope(|scope| {
            scope
                .spawn(move || {
                    let share = pool.share(WorkerShare(Count::from(1)));
                    let bound = pool.for_share(&share);
                    let mut completed = 0_usize;
                    for &width in widths {
                        let mut batch = bound.list(width);
                        if usize::from(width) > 0 {
                            bound.take(rows, width, &mut batch);
                        }
                        bound.give(batch);
                        let mut retained = bound.list(width);
                        let initial = if usize::from(width) > 0 {
                            bound.take_retained(rows, width, &mut retained)
                        } else {
                            Count::from(0)
                        };
                        let charged = bound.recharge_retained(initial, initial);
                        bound.give_retained(charged, retained);
                        completed += 1;
                    }
                    completed
                })
                .join()
                .unwrap_or(0)
        })
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "pool-rounds",
            (actual == *expected)
                .then_some(())
                .ok_or_else(|| ReplayError::new("completed pool rounds differ from capture")),
        );
    }
}

/// Divan growth workload exercising size-class pool `list` -> `take` -> `give` at `count` rows.
pub(crate) fn pool_round(bencher: Bencher<'_, '_>, count: u32) {
    let pool = ColumnPoolService::new(instrumentation::Off);
    let share = pool.share(WorkerShare(Count::from(1)));
    let bound = pool.for_share(&share);
    let rows = RowCount::from(usize::try_from(count).unwrap_or(usize::MAX));
    let width = Count::from(4);
    bencher.bench_local(|| {
        let mut batch = bound.list(width);
        bound.take(rows, width, &mut batch);
        bound.give(black_box(batch));
    });
}
