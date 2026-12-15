//! Encode the byte extents of the first captured tree edges.
use super::catalog::{check_length, verdict};
use super::catalog::{edges, lines};
use instrumentation::Instruments;
use ryo_relations::{CellsService, cells::interface::Cells as _, cells::types::Value};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_table::table::types::{ByteSpan, CellWord};

/// Replay workload for cells.
pub(crate) struct CellsReplay;
/// Prepared workload and output storage for one measured sample.
pub(crate) struct Input {
    /// Inputs decoded once, before timing.
    inputs: Vec<ByteSpan>,
    /// Preallocated storage for observed answers.
    answers: Vec<u64>,
}
impl<I: Instruments> ReplayCase<I> for CellsReplay {
    const OPERATION: OperationId = OperationId::new("relations.cells");
    type Prepared = Input;
    type Expected = Vec<u64>;
    type Output<'a> = &'a [u64];
    fn prepare(
        capture: &Capture,
        _kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let edges = edges(capture)?;
        let inputs: Vec<_> = edges
            .iter()
            .map(|row| ByteSpan {
                start: row[4].into(),
                end: row[5].into(),
            })
            .collect();
        let expected = lines(capture, "span-words.capture")?
            .map(|line| {
                line.parse::<u64>()
                    .map_err(|error| ReplayError::new(error.to_string()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        check_length(capture, <Self as ReplayCase<I>>::OPERATION, inputs.len())?;
        if expected.len() != inputs.len() {
            return Err(ReplayError::new(
                "reference answer count differs from the input count",
            ));
        }
        let answers = Vec::with_capacity(inputs.len());
        Ok(Preparation {
            prepared: Input { inputs, answers },
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        for &input in &state.inputs {
            state
                .answers
                .push(CellsService.to_bits(Value::Span(input)).into());
        }
        &state.answers
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verdict(checks, "stored-span-words", actual == expected.as_slice());
    }
}

use ryo_relations::cells::types::{Flag, Name};
use ryo_table::table::types::CellKind;

/// Price one `Cells::to_bits` per logical input.
pub(crate) fn cells_to_bits(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = [
        Value::File(7_u32.into()),
        Value::Flag(Flag::Raised),
        Value::Flag(Flag::Lowered),
        Value::Number((-5_i64).into()),
        Value::Span(ByteSpan::NO_SPAN),
        Value::Node(13_u64.into()),
        Value::Symbol(11_u32.into()),
        Value::Name(Name {
            hash: 17_u64.into(),
            place: 19_u32.into(),
        }),
    ];
    let workload = super::catalog::scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(CellsService.to_bits(*input));
        }
    });
}
/// Price one `Cells::decode` per logical input.
pub(crate) fn cells_from_bits(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = [
        CellKind::File,
        CellKind::Flag,
        CellKind::Number,
        CellKind::Span,
        CellKind::Node,
        CellKind::Symbol,
    ];
    let workload = super::catalog::scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(
                CellsService.decode(*input, CellWord::from(std::hint::black_box(7_u64))),
            );
        }
    });
}
/// Price one `Cells::node_id` per logical input.
pub(crate) fn cells_node_id(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = [0_u32, 19];
    let workload = super::catalog::scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(CellsService.node_id(7_u32.into(), (*input).into()));
        }
    });
}
/// Price one `Cells::diagnostic_id` per logical input.
pub(crate) fn cells_diagnostic_id(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = [0_u32, 19];
    let workload = super::catalog::scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer =
                std::hint::black_box(CellsService.diagnostic_id(7_u32.into(), (*input).into()));
        }
    });
}
/// Price one `Cells::node_file` per logical input.
pub(crate) fn cells_node_file(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = [0_u64.into(), 0x0001_0000_0003_u64.into()];
    let workload = super::catalog::scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(CellsService.node_file(*input));
        }
    });
}
/// Price one `Cells::node_position` per logical input.
pub(crate) fn cells_node_position(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = [0_u64.into(), 0x0001_0000_0003_u64.into()];
    let workload = super::catalog::scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(CellsService.node_position(*input));
        }
    });
}
/// Price one `Cells::location` per logical input.
pub(crate) fn cells_location(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = [
        ByteSpan::NO_SPAN,
        ByteSpan {
            start: 0_u32.into(),
            end: 13_u32.into(),
        },
    ];
    let workload = super::catalog::scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(CellsService.location(*input));
        }
    });
}
