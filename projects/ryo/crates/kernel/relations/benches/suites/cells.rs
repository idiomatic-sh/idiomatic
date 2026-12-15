//! Encode the byte extents of the first captured tree edges.
use super::catalog;
use divan::Bencher;
use instrumentation::{Instruments, Off};
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::cells::interface::CellsServicePort;
use ryo_relations::cells::types::{Flag, Name, Value};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_table::table::types::{ByteSpan, CellKind, CellWord};

/// Replay workload for cells.
pub(crate) struct CellsReplay;
/// Prepared workload and output storage for one measured sample.
pub(crate) struct Input {
    /// Inputs decoded once, before timing.
    inputs: Vec<ByteSpan>,
    /// Preallocated storage for observed answers.
    answers: Vec<u64>,
}
impl<I: Instruments, W: CellsServicePort + 'static> ReplayCase<I, W> for CellsReplay {
    const OPERATION: OperationId = OperationId::new("relations.cells");
    type Prepared = (W, Input);
    type Expected = Vec<u64>;
    type Output<'a> = &'a [u64];
    fn prepare(
        capture: &Capture,
        kit: W,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let edges = catalog::edges(capture)?;
        let inputs: Vec<_> = edges
            .iter()
            .map(|row| ByteSpan {
                start: row[4].into(),
                end: row[5].into(),
            })
            .collect();
        let expected = catalog::lines(capture, "span-words.capture")?
            .map(|line| {
                line.parse::<u64>()
                    .map_err(|error| ReplayError::new(error.to_string()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        catalog::check_length(capture, <Self as ReplayCase<I, W>>::OPERATION, inputs.len())?;
        if expected.len() != inputs.len() {
            return Err(ReplayError::new(
                "reference answer count differs from the input count",
            ));
        }
        let answers = Vec::with_capacity(inputs.len());
        Ok(Preparation {
            prepared: (kit, Input { inputs, answers }),
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let (worker, input_data) = state;
        for &input in &input_data.inputs {
            input_data
                .answers
                .push(worker.to_bits(Value::Span(input)).into());
        }
        &input_data.answers
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        catalog::verdict(checks, "stored-span-words", actual == expected.as_slice());
    }
}

/// Price one `CellsServicePort::to_bits` per logical input.
pub(crate) fn cells_to_bits(bencher: Bencher<'_, '_>, size: u32) {
    let cells_reader = ryo_relations::factory::new(Off).cells();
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
    let workload = catalog::scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(cells_reader.to_bits(*input));
        }
    });
}
/// Price one `CellsServicePort::decode` per logical input.
pub(crate) fn cells_from_bits(bencher: Bencher<'_, '_>, size: u32) {
    let cells_reader = ryo_relations::factory::new(Off).cells();
    let inputs = [
        CellKind::File,
        CellKind::Flag,
        CellKind::Number,
        CellKind::Span,
        CellKind::Node,
        CellKind::Symbol,
    ];
    let workload = catalog::scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(
                cells_reader.decode(*input, CellWord::from(std::hint::black_box(7_u64))),
            );
        }
    });
}
/// Price one `CellsServicePort::node_id` per logical input.
pub(crate) fn cells_node_id(bencher: Bencher<'_, '_>, size: u32) {
    let cells_reader = ryo_relations::factory::new(Off).cells();
    let inputs = [0_u32, 19];
    let workload = catalog::scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(cells_reader.node_id(7_u32.into(), (*input).into()));
        }
    });
}
/// Price one `CellsServicePort::diagnostic_id` per logical input.
pub(crate) fn cells_diagnostic_id(bencher: Bencher<'_, '_>, size: u32) {
    let cells_reader = ryo_relations::factory::new(Off).cells();
    let inputs = [0_u32, 19];
    let workload = catalog::scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer =
                std::hint::black_box(cells_reader.diagnostic_id(7_u32.into(), (*input).into()));
        }
    });
}
/// Price one `CellsServicePort::node_file` per logical input.
pub(crate) fn cells_node_file(bencher: Bencher<'_, '_>, size: u32) {
    let cells_reader = ryo_relations::factory::new(Off).cells();
    let inputs = [0_u64.into(), 0x0001_0000_0003_u64.into()];
    let workload = catalog::scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(cells_reader.node_file(*input));
        }
    });
}
/// Price one `CellsServicePort::node_position` per logical input.
pub(crate) fn cells_node_position(bencher: Bencher<'_, '_>, size: u32) {
    let cells_reader = ryo_relations::factory::new(Off).cells();
    let inputs = [0_u64.into(), 0x0001_0000_0003_u64.into()];
    let workload = catalog::scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(cells_reader.node_position(*input));
        }
    });
}
/// Price one `CellsServicePort::location` per logical input.
pub(crate) fn cells_location(bencher: Bencher<'_, '_>, size: u32) {
    let cells_reader = ryo_relations::factory::new(Off).cells();
    let inputs = [
        ByteSpan::NO_SPAN,
        ByteSpan {
            start: 0_u32.into(),
            end: 13_u32.into(),
        },
    ];
    let workload = catalog::scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(cells_reader.location(*input));
        }
    });
}
