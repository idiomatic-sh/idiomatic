//! Project the captured requests through the original catalog descriptors.
use super::catalog;
use divan::Bencher;
use instrumentation::{Instruments, Off};
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::catalog::types::Expansions::{Excluded, Included};
use ryo_relations::catalog::types::NodeExtent::{Embedded, Own};
use ryo_relations::catalog::{
    schema::{SourceDependency, SourceDependencyRow},
    types::{Relation, RowScope},
};
use ryo_relations::cells::interface::CellsServicePort;
use ryo_relations::cells::types::FileId;
use ryo_relations::form::interface::FormServicePort;
use ryo_relations::form::schema::{EncodedEntry, TypedEntry};
use ryo_relations::row_writer::interface::RowWriterServicePort;
use ryo_relations::row_writer::types::{Missing, PartialReport, ReportScope};
use ryo_replay::{
    Capture, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_table::table::types::{ByteSpan, CellWord};

/// Replay workload for form.
pub(crate) struct FormReplay;
/// Prepared workload and output storage for one measured sample.
pub(crate) struct Input {
    /// Inputs decoded once, before timing.
    inputs: Vec<Relation>,
    /// Preallocated storage for observed answers.
    answers: Vec<RowScope>,
}
impl<I: Instruments, W: CatalogServicePort + 'static> ReplayCase<I, W> for FormReplay {
    const OPERATION: OperationId = OperationId::new("relations.form");
    type Prepared = (W, Input);
    type Expected = Vec<RowScope>;
    type Output<'a> = &'a [RowScope];
    fn prepare(
        capture: &Capture,
        kit: W,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = catalog::relations(capture)?;
        let expected: Vec<RowScope> = catalog::lines(capture, "descriptors.capture")?
            .map(|line| {
                let (_class, scope) = line
                    .split_once('\t')
                    .ok_or_else(|| ReplayError::new("expected class and scope"))?;
                match scope {
                    "File" => Ok(RowScope::File),
                    "Project" => Ok(RowScope::Project),
                    other => Err(ReplayError::new(format!("unknown descriptor {other}"))),
                }
            })
            .collect::<Result<_, _>>()?;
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
        let (worker, state) = state;
        for &input in &state.inputs {
            state.answers.push(worker.scope_of(input));
        }
        &state.answers
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        catalog::verdict(checks, "scope-of", actual == expected.as_slice());
    }
}

/// Price one `CatalogServicePort::scope_of` per logical input.
pub(crate) fn form_scope_of(bencher: Bencher<'_, '_>, size: u32) {
    let worker = crate::composition::catalog(Off);
    let inputs = worker.all();
    let workload = catalog::scheduled(inputs, size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(worker.scope_of(*input));
        }
    });
}
/// Price one `CatalogServicePort::key_columns` per logical input.
pub(crate) fn form_key_columns(bencher: Bencher<'_, '_>, size: u32) {
    let worker = crate::composition::catalog(Off);
    let inputs = worker.all();
    let workload = catalog::scheduled(inputs, size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(worker.key_columns(*input));
        }
    });
}
/// Price one `CatalogServicePort::fact_form` per logical input.
pub(crate) fn form_fact_form(bencher: Bencher<'_, '_>, size: u32) {
    let worker = crate::composition::catalog(Off);
    let inputs = worker.all();
    let workload = catalog::scheduled(inputs, size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(worker.fact_form(*input));
        }
    });
}
/// Price one `CatalogServicePort::tree_reading` per logical input.
pub(crate) fn form_tree_reading(bencher: Bencher<'_, '_>, size: u32) {
    let worker = crate::composition::catalog(Off);
    let inputs = worker.all();
    let workload = catalog::scheduled(inputs, size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(worker.tree_reading(*input));
        }
    });
}
/// Price one `CatalogServicePort::is_key` per logical input.
pub(crate) fn form_is_key(bencher: Bencher<'_, '_>, size: u32) {
    let worker = crate::composition::catalog(Off);
    let inputs = catalog::all_columns();
    let workload = catalog::scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(worker.is_key(*input));
        }
    });
}
/// Price one `CatalogServicePort::effective_extent` per logical input.
pub(crate) fn form_effective_extent(bencher: Bencher<'_, '_>, size: u32) {
    let worker = crate::composition::catalog(Off);
    let inputs = [
        (Own, Included),
        (Own, Excluded),
        (Embedded, Included),
        (Embedded, Excluded),
    ];
    let workload = catalog::scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(worker.effective_extent(input.0, input.1));
        }
    });
}
/// Price one `CatalogServicePort::covers_own_tree_for` per logical input.
pub(crate) fn form_covers_own_tree_for(bencher: Bencher<'_, '_>, size: u32) {
    let worker = crate::composition::catalog(Off);
    let inputs = worker
        .all()
        .iter()
        .flat_map(|&relation| [(relation, Included), (relation, Excluded)])
        .collect::<Vec<_>>();
    let workload = catalog::scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(worker.covers_own_tree_for(input.0, input.1));
        }
    });
}

/// Parse a typed source dependency from its separate file, span and symbol fields.
fn dependency(capture: &Capture) -> Result<SourceDependencyRow, ReplayError> {
    let values = catalog::lines(capture, "input.capture")?
        .next()
        .ok_or_else(|| ReplayError::new("missing source dependency"))?
        .split_ascii_whitespace()
        .map(|field| {
            field
                .parse::<u32>()
                .map_err(|error| ReplayError::new(error.to_string()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let &[source, target, start, end, written] = values.as_slice() else {
        return Err(ReplayError::new("invalid dependency width"));
    };
    Ok(SourceDependencyRow {
        source: source.into(),
        target: target.into(),
        span: ByteSpan {
            start: start.into(),
            end: end.into(),
        },
        written: written.into(),
    })
}

/// Project a wire row to its reference text after measurement.
fn stored(relation: Relation, words: &[CellWord]) -> String {
    let mut text = format!("{relation:?}");
    for word in words {
        text.push(' ');
        text.push_str(&u64::from(*word).to_string());
    }
    text
}

/// One independently selected row encoding.
pub(crate) struct EncodeReplay;
impl EncodeReplay {
    /// The production point sampled for this operation.
    pub(crate) const POINT: &'static str = "relations.cells.encode-row";
}
impl<W: CellsServicePort + 'static> ReplayCase<RecordingKit, W> for EncodeReplay {
    const OPERATION: OperationId = OperationId::new(Self::POINT);
    type Prepared = (W, SourceDependencyRow);
    type Expected = String;
    type Output<'a> = [CellWord; 4];
    fn prepare(
        capture: &Capture,
        kit: W,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        catalog::check_length(capture, <Self as ReplayCase<RecordingKit, W>>::OPERATION, 1)?;
        let expected = catalog::lines(capture, "expected.capture")?
            .next()
            .ok_or_else(|| ReplayError::new("missing encoded row"))?
            .to_owned();
        Ok(Preparation {
            prepared: (kit, dependency(capture)?),
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.0.encode_row::<SourceDependency>(state.1)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        catalog::verdict(
            checks,
            "encoded-dependency",
            stored(Relation::SourceDependency, &actual) == *expected,
        );
    }
}

/// One typed row and the file-qualified report emitted after it.
pub(crate) struct Batch {
    /// Buffered row to drain.
    row: Option<SourceDependencyRow>,
    /// Partial scope.
    file: FileId,
    /// Original diagnostic.
    report: String,
}

/// Keep the two expected events and one overflow slot on the stack.
pub(crate) type Events<'a> = [Option<EncodedEntry<'a>>; 3];

/// Validate the exact sequence, including absence of any extra output.
fn verify_events(expected: &[String], actual: &Events<'_>, checks: &mut OracleChecks) {
    let matched = match actual {
        [
            Some(EncodedEntry::SourceDependency(words)),
            Some(EncodedEntry::Partial(source, PartialReport::File(file, report, missing))),
            None,
        ] => {
            let text = <&str>::from(*report);
            [
                stored(Relation::SourceDependency, words),
                format!("{source:?} {} {text} {missing:?}", u32::from(*file)),
            ] == expected
        }
        _ => false,
    };
    catalog::verdict(checks, "ordered-row-and-partial", matched);
}

/// The batch and partial selectors share an exact row, scope and diagnostic reference.
fn project_input(
    capture: &Capture,
    operation: OperationId,
    calls: usize,
) -> Result<(Batch, Vec<String>), ReplayError> {
    catalog::check_length(capture, operation, calls)?;
    let (file, report) = catalog::lines(capture, "input.capture")?
        .nth(1)
        .and_then(|row| row.split_once(' '))
        .ok_or_else(|| ReplayError::new("missing partial"))?;
    let file = file
        .parse::<u32>()
        .map_err(|error| ReplayError::new(error.to_string()))?;
    let batch = Batch {
        row: Some(dependency(capture)?),
        file: file.into(),
        report: report.to_owned(),
    };
    let expected = catalog::lines(capture, "expected.capture")?
        .map(str::to_owned)
        .collect::<Vec<_>>();
    if expected.len() != 2 {
        return Err(ReplayError::new("expected one row and one report"));
    }
    Ok((batch, expected))
}

impl Counterexample<FormReplay> for RowScope {
    fn change(&mut self) -> Result<(), ReplayError> {
        *self = match self {
            Self::File => Self::Project,
            Self::Project => Self::File,
        };
        Ok(())
    }
}

/// Drain a dependency row and its partial through the injected projector.
pub(crate) struct ProjectReplay;
impl ProjectReplay {
    /// The production point sampled for this operation.
    pub(crate) const POINT: &'static str = "relations.form.project";
}
impl<W: FormServicePort + 'static> ReplayCase<RecordingKit, W> for ProjectReplay {
    const OPERATION: OperationId = OperationId::new(Self::POINT);
    type Prepared = (W, Batch);
    type Expected = Vec<String>;
    type Output<'a> = Events<'a>;
    fn prepare(
        capture: &Capture,
        kit: W,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (batch, expected) =
            project_input(capture, <Self as ReplayCase<RecordingKit, W>>::OPERATION, 2)?;
        Ok(Preparation {
            prepared: (kit, batch),
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let (worker, batch) = state;
        let row = batch.row.take().map(TypedEntry::SourceDependency);
        let partial = TypedEntry::Partial {
            relation: Relation::SourceDependency,
            scope: ReportScope::File(batch.file),
            report: batch.report.as_str().into(),
            missing: Missing::Any,
        };
        let mut events = worker.project_rows(row.into_iter().chain([partial]));
        [events.next(), events.next(), events.next()]
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_events(expected, &actual, checks);
    }
}

/// Deliver a file-scoped partial independently of row projection.
pub(crate) struct PartialReplay;
impl PartialReplay {
    /// The production point sampled for this operation.
    pub(crate) const POINT: &'static str = "relations.row_writer.partial";
}
impl<W: RowWriterServicePort + 'static, C: CellsServicePort + 'static>
    ReplayCase<RecordingKit, (W, C)> for PartialReplay
{
    const OPERATION: OperationId = OperationId::new(Self::POINT);
    type Prepared = ((W, C), Batch);
    type Expected = Vec<String>;
    type Output<'a> = Events<'a>;
    fn prepare(
        capture: &Capture,
        kit: (W, C),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (batch, expected) = project_input(
            capture,
            <Self as ReplayCase<RecordingKit, (W, C)>>::OPERATION,
            1,
        )?;
        Ok(Preparation {
            prepared: (kit, batch),
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let ((worker, cells), batch) = state;
        let row = batch
            .row
            .take()
            .map(|row| EncodedEntry::SourceDependency(cells.encode_row::<SourceDependency>(row)));
        let partial = worker.deliver(
            ReportScope::File(batch.file),
            batch.report.as_str().into(),
            Missing::Any,
        );
        [
            row,
            Some(EncodedEntry::Partial(Relation::SourceDependency, partial)),
            None,
        ]
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_events(expected, &actual, checks);
    }
}
