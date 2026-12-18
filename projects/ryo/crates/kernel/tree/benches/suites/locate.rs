//! Place every distinct span boundary, end-of-file and first invalid offset.
use crate::factory;
use crate::factory::Trace;
use divan::Bencher;
use instrumentation::Off;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use ryo_tree::locate::interface::LocateServicePort as _;
use ryo_tree::locate::types::Place;
use ryo_tree::trees::interface::TreesServicePort;

/// Place observed source offsets.
pub(crate) struct LocateReplay;
impl<F: TreesServicePort> ReplayCase<RecordingKit, F> for LocateReplay {
    const OPERATION: OperationId = OperationId::new("tree.locate.place");
    type Prepared = (F::Locate, String, Vec<u32>, Vec<Place>);
    type Expected = (Vec<Option<(u32, u32)>>, Vec<Place>, Vec<Place>);
    type Output<'a> = &'a [Place];
    fn prepare(
        capture: &Capture,
        kit: F,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let trace = Trace::load(capture)?;
        if capture.operation_count(<Self as ReplayCase<RecordingKit, F>>::OPERATION)?
            != u64::try_from(trace.places.len())
                .map_err(|error| ReplayError::new(error.to_string()))?
        {
            return Err(ReplayError::new("wrong location count"));
        }
        let out = Vec::with_capacity(trace.places.len());
        let (positions, expected): (Vec<u32>, Vec<_>) = trace.places.into_iter().unzip();
        // Compose the production Off worker once, then walk precisely the same offsets.
        let mut off = factory::trees(Off).locate();
        off.next_file();
        let off_answers = positions
            .iter()
            .map(|position| off.place_of(trace.source.as_bytes().into(), (*position).into()))
            .collect();
        // Revisit the physical source as a new file in reverse query order. This additional
        // oracle stays outside the timed, recorded traversal.
        off.next_file();
        let reversed = positions
            .iter()
            .rev()
            .map(|position| off.place_of(trace.source.as_bytes().into(), (*position).into()))
            .collect();
        Ok(Preparation {
            prepared: (kit.locate(), trace.source, positions, out),
            expected: (expected, off_answers, reversed),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.0.next_file();
        state.3.extend(
            state
                .2
                .iter()
                .map(|i| state.0.place_of(state.1.as_bytes().into(), (*i).into())),
        );
        &state.3
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        factory::check(checks, "off-and-recorded-positions", actual == expected.1);
        factory::check(
            checks,
            "reversed-positions-after-file-reset",
            actual.iter().rev().eq(&expected.2),
        );
        factory::check(
            checks,
            "source-lines-and-character-columns",
            actual
                .iter()
                .map(|place| match place {
                    Place::At { line, column } => Some((u32::from(*line), u32::from(*column))),
                    Place::Missing => None,
                })
                .eq(expected.0.iter().copied()),
        );
    }
}

/// Price valid positions ending at EOF on a worker whose file cache is built by the first lookup.
pub(crate) fn place_of(bench: Bencher<'_, '_>, size: u32) {
    let file = b"x\n".repeat(usize::try_from(size).unwrap_or(usize::MAX));
    let mut service = factory::trees(Off).locate();
    bench.bench_local(|| {
        service.next_file();
        for ordinal in 1..=size {
            let _place = std::hint::black_box(
                service.place_of(file.as_slice().into(), (2 * ordinal).into()),
            );
        }
    });
}
/// Price the public per-file reset at both request volumes.
pub(crate) fn next_file(bench: Bencher<'_, '_>, size: u32) {
    let mut service = factory::trees(Off).locate();
    bench.bench_local(|| {
        for _ in 0..size {
            std::hint::black_box(&mut service).next_file();
        }
    });
}
