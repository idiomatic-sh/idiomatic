//! Project the captured requests through the original catalog descriptors.
use super::catalog;
use divan::Bencher;
use instrumentation::{Instruments, Off};
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::catalog::types::{Class, Relation, RelationLookup};
use ryo_relations::description::interface::DescriptionServicePort;
use ryo_relations::description::types::ColumnDescription;
use ryo_replay::{
    Capture, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};

/// Replay workload for description.
pub(crate) struct DescriptionReplay;
/// Prepared workload and output storage for one measured sample.
pub(crate) struct Input {
    /// Inputs decoded once, before timing.
    inputs: Vec<Relation>,
    /// Preallocated storage for observed answers.
    answers: Vec<Class>,
}
impl<I: Instruments, W: DescriptionServicePort + 'static> ReplayCase<I, W> for DescriptionReplay {
    const OPERATION: OperationId = OperationId::new("relations.description");
    type Prepared = (W, Input);
    type Expected = Vec<Class>;
    type Output<'a> = &'a [Class];
    fn prepare(
        capture: &Capture,
        kit: W,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = catalog::relations(capture)?;
        let expected: Vec<Class> = catalog::lines(capture, "descriptors.capture")?
            .map(|line| {
                let (class, _scope) = line
                    .split_once('\t')
                    .ok_or_else(|| ReplayError::new("expected class and scope"))?;
                match class {
                    "Code" => Ok(Class::Code),
                    "Document" => Ok(Class::Document),
                    "Engine" => Ok(Class::Engine),
                    "Keyed" => Ok(Class::Keyed),
                    "Lexical" => Ok(Class::Lexical),
                    "Literal" => Ok(Class::Literal),
                    "Manifest" => Ok(Class::Manifest),
                    "Structure" => Ok(Class::Structure),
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
        let (worker, input_data) = state;
        for &input in &input_data.inputs {
            input_data.answers.push(worker.class_of(input));
        }
        &input_data.answers
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        catalog::verdict(checks, "class-of", actual == expected.as_slice());
    }
}

/// Price one `DescriptionServicePort::class_of` per logical input.
pub(crate) fn description_class_of(bencher: Bencher<'_, '_>, size: u32) {
    let description_reader = crate::composition::catalog(Off).description();
    let catalog_reader = crate::composition::catalog(Off);
    let inputs = catalog_reader.all();
    let workload = catalog::scheduled(inputs, size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(description_reader.class_of(*input));
        }
    });
}
/// Price one `DescriptionServicePort::folder_of` per logical input.
pub(crate) fn description_folder_of(bencher: Bencher<'_, '_>, size: u32) {
    let description_reader = crate::composition::catalog(Off).description();
    let catalog_reader = crate::composition::catalog(Off);
    let inputs = catalog_reader.all();
    let workload = catalog::scheduled(inputs, size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(description_reader.folder_of(*input));
        }
    });
}
/// Price one `DescriptionServicePort::needs_notes` per logical input.
pub(crate) fn description_needs_notes(bencher: Bencher<'_, '_>, size: u32) {
    let description_reader = crate::composition::catalog(Off).description();
    let catalog_reader = crate::composition::catalog(Off);
    let inputs = catalog_reader.all();
    let workload = catalog::scheduled(inputs, size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(description_reader.needs_notes(*input));
        }
    });
}
/// Price one `DescriptionServicePort::promise_of` per logical input.
pub(crate) fn description_promise_of(bencher: Bencher<'_, '_>, size: u32) {
    let description_reader = crate::composition::catalog(Off).description();
    let catalog_reader = crate::composition::catalog(Off);
    let inputs = catalog_reader.all();
    let workload = catalog::scheduled(inputs, size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(description_reader.promise_of(*input));
        }
    });
}
/// Price one `DescriptionServicePort::provenance_of` per logical input.
pub(crate) fn description_provenance_of(bencher: Bencher<'_, '_>, size: u32) {
    let description_reader = crate::composition::catalog(Off).description();
    let catalog_reader = crate::composition::catalog(Off);
    let inputs = catalog_reader.all();
    let workload = catalog::scheduled(inputs, size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(description_reader.provenance_of(*input));
        }
    });
}
/// Price one `DescriptionServicePort::vocabulary_of` per logical input.
pub(crate) fn description_vocabulary_of(bencher: Bencher<'_, '_>, size: u32) {
    let description_reader = crate::composition::catalog(Off).description();
    let inputs = catalog::all_columns();
    let workload = catalog::scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(description_reader.vocabulary_of(*input));
        }
    });
}

/// Resolve the declared storage and vocabulary of every requested field.
pub(crate) struct ColumnsReplay;
impl ColumnsReplay {
    /// Select exactly the production point priced by this replay.
    pub(crate) const POINT: &'static str = "relations.description.columns";
}
impl<C: CatalogServicePort + 'static, W: DescriptionServicePort + 'static>
    ReplayCase<RecordingKit, (C, W)> for ColumnsReplay
{
    const OPERATION: OperationId = OperationId::new(Self::POINT);
    type Prepared = (W, C, Relation);
    type Expected = Vec<String>;
    type Output<'a> = Vec<ColumnDescription>;
    fn prepare(
        capture: &Capture,
        kit: (C, W),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        catalog::check_length(
            capture,
            <Self as ReplayCase<RecordingKit, (C, W)>>::OPERATION,
            1,
        )?;
        let name = catalog::lines(capture, "input.capture")?
            .next()
            .ok_or_else(|| ReplayError::new("missing schema source"))?;
        let RelationLookup::Found(relation) = kit.0.relation_named(name.into()) else {
            return Err(ReplayError::new("unknown schema source"));
        };
        let expected = catalog::lines(capture, "columns.capture")?
            .map(str::to_owned)
            .collect::<Vec<_>>();
        if expected.is_empty() {
            return Err(ReplayError::new("empty column reference"));
        }
        Ok(Preparation {
            prepared: (kit.1, kit.0, relation),
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state
            .0
            .describe(
                state
                    .1
                    .declared_fields(state.2)
                    .iter()
                    .map(|&column| state.1.field(column)),
            )
            .0
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        catalog::verdict(
            checks,
            "ordered-column-descriptions",
            actual
                .iter()
                .map(|field| format!("{} {:?} {:?}", field.name.as_ref(), field.kind, field.words))
                .eq(expected.iter().map(String::as_str)),
        );
    }
}

impl Counterexample<DescriptionReplay> for Class {
    fn change(&mut self) -> Result<(), ReplayError> {
        *self = if matches!(self, Self::Code) {
            Self::Document
        } else {
            Self::Code
        };
        Ok(())
    }
}
