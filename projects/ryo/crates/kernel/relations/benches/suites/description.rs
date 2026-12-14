//! Project the captured requests through the original catalog descriptors.
use super::catalog::{check_length, verdict};
use super::catalog::{lines, relations};
use instrumentation::Instruments;
use ryo_relations::{
    DescriptionService,
    catalog::types::{Class, Relation},
    description::interface::Description as _,
};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};

/// Replay workload for description.
pub(crate) struct DescriptionReplay;
/// Prepared workload and output storage for one measured sample.
pub(crate) struct Input {
    /// Inputs decoded once, before timing.
    inputs: Vec<Relation>,
    /// Preallocated storage for observed answers.
    answers: Vec<Class>,
}
impl<I: Instruments> ReplayCase<I> for DescriptionReplay {
    const OPERATION: OperationId = OperationId::new("relations.description");
    type Prepared = Input;
    type Expected = Vec<Class>;
    type Output<'a> = &'a [Class];
    fn prepare(
        capture: &Capture,
        _kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = relations(capture)?;
        let expected: Vec<Class> = lines(capture, "descriptors.capture")?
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
            state.answers.push(DescriptionService.class_of(input));
        }
        &state.answers
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verdict(checks, "class-of", actual == expected.as_slice());
    }
}

use ryo_relations::catalog::interface::Catalog as _;

/// Price one `Description::class_of` per logical input.
pub(crate) fn description_class_of(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = ryo_relations::CatalogService.all();
    let workload = super::catalog::scheduled(inputs, size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(DescriptionService.class_of(*input));
        }
    });
}
/// Price one `Description::folder_of` per logical input.
pub(crate) fn description_folder_of(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = ryo_relations::CatalogService.all();
    let workload = super::catalog::scheduled(inputs, size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(DescriptionService.folder_of(*input));
        }
    });
}
/// Price one `Description::needs_notes` per logical input.
pub(crate) fn description_needs_notes(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = ryo_relations::CatalogService.all();
    let workload = super::catalog::scheduled(inputs, size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(DescriptionService.needs_notes(*input));
        }
    });
}
/// Price one `Description::promise_of` per logical input.
pub(crate) fn description_promise_of(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = ryo_relations::CatalogService.all();
    let workload = super::catalog::scheduled(inputs, size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(DescriptionService.promise_of(*input));
        }
    });
}
/// Price one `Description::provenance_of` per logical input.
pub(crate) fn description_provenance_of(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = ryo_relations::CatalogService.all();
    let workload = super::catalog::scheduled(inputs, size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(DescriptionService.provenance_of(*input));
        }
    });
}
/// Price one `Description::vocabulary_of` per logical input.
pub(crate) fn description_vocabulary_of(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = super::catalog::all_columns();
    let workload = super::catalog::scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(DescriptionService.vocabulary_of(*input));
        }
    });
}

use ryo_relations::catalog::interface::ResolveCatalog as _;
use ryo_relations::catalog::types::RelationLookup;
use ryo_relations::description::interface::DescribeColumns as _;
use ryo_relations::description::service::DescriptionReader;
use ryo_relations::description::types::ColumnDescription;
use ryo_replay::{ComponentKit, RecordingKit};

/// Resolve the declared storage and vocabulary of every requested field.
pub(crate) struct ColumnsReplay;
impl ReplayCase<RecordingKit> for ColumnsReplay {
    const OPERATION: OperationId = OperationId::new("relations.description.columns");
    type Prepared = (
        DescriptionReader<DescriptionService, ComponentKit>,
        Relation,
    );
    type Expected = Vec<String>;
    type Output<'a> = Vec<ColumnDescription>;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_length(capture, Self::OPERATION, 1)?;
        let name = lines(capture, "input.capture")?
            .next()
            .ok_or_else(|| ReplayError::new("missing schema source"))?;
        let RelationLookup::Found(relation) =
            ryo_relations::CatalogService.relation_named(name.into())
        else {
            return Err(ReplayError::new("unknown schema source"));
        };
        let expected = lines(capture, "columns.capture")?
            .map(str::to_owned)
            .collect::<Vec<_>>();
        if expected.is_empty() {
            return Err(ReplayError::new("empty column reference"));
        }
        Ok(Preparation {
            prepared: (
                DescriptionReader::new(
                    DescriptionService,
                    kit.at_point("relations.description.columns"),
                ),
                relation,
            ),
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.0.describe(
            ryo_relations::CatalogService
                .declared_fields(state.1)
                .iter()
                .map(|&column| ryo_relations::CatalogService.field(column)),
        )
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verdict(
            checks,
            "ordered-column-descriptions",
            actual
                .iter()
                .map(|field| format!("{} {:?} {:?}", field.name.as_ref(), field.kind, field.words))
                .eq(expected.iter().map(String::as_str)),
        );
    }
}

impl ryo_replay::Counterexample<DescriptionReplay> for Class {
    fn change(&mut self) -> Result<(), ReplayError> {
        *self = if matches!(self, Self::Code) {
            Self::Document
        } else {
            Self::Code
        };
        Ok(())
    }
}
