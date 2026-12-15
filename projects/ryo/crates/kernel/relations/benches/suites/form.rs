//! Project the captured requests through the original catalog descriptors.
use super::catalog::{check_length, verdict};
use super::catalog::{lines, relations};
use instrumentation::Instruments;
use ryo_relations::{
    CatalogService,
    catalog::interface::Catalog as _,
    catalog::types::{Relation, RowScope},
};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};

/// Replay workload for form.
pub(crate) struct FormReplay;
/// Prepared workload and output storage for one measured sample.
pub(crate) struct Input {
    /// Inputs decoded once, before timing.
    inputs: Vec<Relation>,
    /// Preallocated storage for observed answers.
    answers: Vec<RowScope>,
}
impl<I: Instruments> ReplayCase<I> for FormReplay {
    const OPERATION: OperationId = OperationId::new("relations.form");
    type Prepared = Input;
    type Expected = Vec<RowScope>;
    type Output<'a> = &'a [RowScope];
    fn prepare(
        capture: &Capture,
        _kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = relations(capture)?;
        let expected: Vec<RowScope> = lines(capture, "descriptors.capture")?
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
            state.answers.push(CatalogService.scope_of(input));
        }
        &state.answers
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verdict(checks, "scope-of", actual == expected.as_slice());
    }
}

use ryo_relations::{
    catalog::types::Expansions::{Excluded, Included},
    catalog::types::NodeExtent::{Embedded, Own},
};

/// Price one `Catalog::scope_of` per logical input.
pub(crate) fn form_scope_of(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = CatalogService.all();
    let workload = super::catalog::scheduled(inputs, size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(CatalogService.scope_of(*input));
        }
    });
}
/// Price one `Catalog::key_columns` per logical input.
pub(crate) fn form_key_columns(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = CatalogService.all();
    let workload = super::catalog::scheduled(inputs, size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(CatalogService.key_columns(*input));
        }
    });
}
/// Price one `Catalog::fact_form` per logical input.
pub(crate) fn form_fact_form(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = CatalogService.all();
    let workload = super::catalog::scheduled(inputs, size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(CatalogService.fact_form(*input));
        }
    });
}
/// Price one `Catalog::tree_reading` per logical input.
pub(crate) fn form_tree_reading(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = CatalogService.all();
    let workload = super::catalog::scheduled(inputs, size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(CatalogService.tree_reading(*input));
        }
    });
}
/// Price one `Catalog::is_key` per logical input.
pub(crate) fn form_is_key(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = super::catalog::all_columns();
    let workload = super::catalog::scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(CatalogService.is_key(*input));
        }
    });
}
/// Price one `Catalog::effective_extent` per logical input.
pub(crate) fn form_effective_extent(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = [
        (Own, Included),
        (Own, Excluded),
        (Embedded, Included),
        (Embedded, Excluded),
    ];
    let workload = super::catalog::scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(CatalogService.effective_extent(input.0, input.1));
        }
    });
}
/// Price one `Catalog::covers_own_tree_for` per logical input.
pub(crate) fn form_covers_own_tree_for(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = CatalogService
        .all()
        .iter()
        .flat_map(|&relation| [(relation, Included), (relation, Excluded)])
        .collect::<Vec<_>>();
    let workload = super::catalog::scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer =
                std::hint::black_box(CatalogService.covers_own_tree_for(input.0, input.1));
        }
    });
}

use ryo_relations::catalog::types::{SourceDependency, SourceDependencyRow};
use ryo_relations::cells::interface::EncodeRow as _;
use ryo_relations::cells::service::RowEncoder;
use ryo_relations::form::interface::{EncodedRows, ProjectRows as _, TypedBatch};
use ryo_relations::form::service::FormService;
use ryo_relations::row_writer::interface::ReportDelivery as _;
use ryo_relations::row_writer::service::RowWriterService;
use ryo_relations::row_writer::types::ReportScope;
use ryo_relations::{
    cells::types::FileId,
    row_writer::interface::{RowWriter, Rows},
    row_writer::types::{Missing, ReportText},
};
use ryo_replay::{ComponentKit, RecordingKit};
use ryo_table::table::types::{ByteSpan, CellWord};

/// Parse a typed source dependency from its separate file, span and symbol fields.
fn dependency(capture: &Capture) -> Result<SourceDependencyRow, ReplayError> {
    let values = lines(capture, "input.capture")?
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
impl ReplayCase<RecordingKit> for EncodeReplay {
    const OPERATION: OperationId = OperationId::new("relations.cells.encode-row");
    type Prepared = (RowEncoder<ComponentKit>, SourceDependencyRow);
    type Expected = String;
    type Output<'a> = [CellWord; 4];
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_length(capture, Self::OPERATION, 1)?;
        let expected = lines(capture, "expected.capture")?
            .next()
            .ok_or_else(|| ReplayError::new("missing encoded row"))?
            .to_owned();
        Ok(Preparation {
            prepared: (
                RowEncoder::new(kit.at_point("relations.cells.encode-row")),
                dependency(capture)?,
            ),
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
        verdict(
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
impl TypedBatch for Batch {
    fn drain(&mut self, out: &mut impl RowWriter) {
        if let Some(row) = self.row.take() {
            out.write(row);
            Rows::<SourceDependencyRow>::partial_at(
                out,
                self.file,
                self.report.as_str().into(),
                Missing::Any,
            );
        }
    }
}

/// One observation in emission order.
pub(crate) enum Event {
    /// Four stored words or a malformed width.
    Row(Relation, [CellWord; 4]),
    /// An unexpected width can never match the captured row.
    WrongWidth,
    /// The relation, scope and report that followed it.
    Partial(Relation, ReportScope, String, Missing),
}
/// Preserve duplicates and emission order for comparison.
pub(crate) struct Sink(Vec<Event>);
impl EncodedRows for Sink {
    fn words(&mut self, relation: Relation, words: &[CellWord]) {
        self.0.push(match words.try_into() {
            Ok(row) => Event::Row(relation, row),
            Err(_) => Event::WrongWidth,
        });
    }
    fn report(
        &mut self,
        relation: Relation,
        scope: ReportScope,
        report: ReportText<'_>,
        missing: Missing,
    ) {
        self.0.push(Event::Partial(
            relation,
            scope,
            <&str>::from(report).to_owned(),
            missing,
        ));
    }
}

/// Drain the dependency batch through the same projection as live project reads.
pub(crate) struct ProjectReplay;
impl ReplayCase<RecordingKit> for ProjectReplay {
    const OPERATION: OperationId = OperationId::new("relations.form.project");
    type Prepared = (
        FormService<RowEncoder<ComponentKit>, RowWriterService<ComponentKit>, ComponentKit>,
        Batch,
        Sink,
    );
    type Expected = Vec<String>;
    type Output<'a> = &'a [Event];
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (batch, expected) = project_input(capture, Self::OPERATION)?;
        let kit = kit.at_point(<&str>::from(Self::OPERATION));
        let projector = FormService::new(
            RowEncoder::new(kit.clone()),
            RowWriterService::new(kit.clone()),
            kit,
        );
        Ok(Preparation {
            prepared: (projector, batch, Sink(Vec::with_capacity(2))),
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.0.project_rows(&mut state.1, &mut state.2);
        &state.2.0
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let matched = match actual {
            [
                Event::Row(relation, words),
                Event::Partial(source, ReportScope::File(file), report, missing),
            ] => {
                [
                    stored(*relation, words),
                    format!("{source:?} {} {report} {missing:?}", u32::from(*file)),
                ] == expected.as_slice()
            }
            _ => false,
        };
        verdict(checks, "ordered-row-and-partial", matched);
    }
}

/// A typed dependency sink for the direct partial-delivery entry.
impl Rows<SourceDependencyRow> for Sink {
    fn write(&mut self, row: SourceDependencyRow) {
        use ryo_relations::catalog::interface::RelationsItem as _;
        self.words(Relation::SourceDependency, &SourceDependency::words(row));
    }

    fn partial(&mut self, report: ReportText<'_>, missing: Missing) {
        self.report(
            Relation::SourceDependency,
            ReportScope::Project,
            report,
            missing,
        );
    }

    fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing) {
        self.report(
            Relation::SourceDependency,
            ReportScope::File(file),
            report,
            missing,
        );
    }
}

/// Measure file-scoped delivery independently of encoding and batch preparation.
pub(crate) struct PartialReplay;
impl ReplayCase<RecordingKit> for PartialReplay {
    const OPERATION: OperationId = OperationId::new("relations.row_writer.partial");
    type Prepared = (RowWriterService<ComponentKit>, Batch, Sink);
    type Expected = Vec<String>;
    type Output<'a> = &'a [Event];
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (batch, expected) = project_input(capture, Self::OPERATION)?;
        Ok(Preparation {
            prepared: (
                RowWriterService::new(kit.at_point(<&str>::from(Self::OPERATION))),
                batch,
                Sink(Vec::with_capacity(2)),
            ),
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let (writer, batch, sink) = state;
        if let Some(row) = batch.row.take() {
            sink.write(row);
        }
        writer.deliver(
            sink,
            ReportScope::File(batch.file),
            batch.report.as_str().into(),
            Missing::Any,
        );
        &sink.0
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        ProjectReplay::verify(expected, actual, checks);
    }
}

/// The batch and partial selectors share an exact row, scope and diagnostic reference.
fn project_input(
    capture: &Capture,
    operation: OperationId,
) -> Result<(Batch, Vec<String>), ReplayError> {
    check_length(capture, operation, 1)?;
    let (file, report) = lines(capture, "input.capture")?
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
    let expected = lines(capture, "expected.capture")?
        .map(str::to_owned)
        .collect::<Vec<_>>();
    if expected.len() != 2 {
        return Err(ReplayError::new("expected one row and one report"));
    }
    Ok((batch, expected))
}

impl ryo_replay::Counterexample<FormReplay> for RowScope {
    fn change(&mut self) -> Result<(), ReplayError> {
        *self = match self {
            Self::File => Self::Project,
            Self::Project => Self::File,
        };
        Ok(())
    }
}
