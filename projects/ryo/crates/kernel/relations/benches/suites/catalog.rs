//! The actual sequence of table-schema requests during frozen Django analysis.
use divan::Bencher;
use instrumentation::{Instruments, Off};
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::catalog::{
    schema::Function,
    types::{Column, Relation, RelationLookup, SourceLookup},
};
use ryo_relations::description::types::HostKind;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::str::Lines;

/// Directory holding the standard four-corpus catalog fixtures.
pub(crate) fn subject_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/catalog")
}
/// Decode one authenticated payload as newline-delimited records.
pub(crate) fn lines<'a>(capture: &'a Capture, path: &str) -> Result<Lines<'a>, ReplayError> {
    str::from_utf8(capture.file(path)?)
        .map(str::lines)
        .map_err(|error| ReplayError::new(error.to_string()))
}
/// Require the captured event count for this operation.
pub(crate) fn check_length(
    capture: &Capture,
    id: OperationId,
    actual: usize,
) -> Result<(), ReplayError> {
    let expected = capture.operation_count(id)?;
    if u64::try_from(actual) == Ok(expected) && actual > 0 {
        Ok(())
    } else {
        Err(ReplayError::new(format!(
            "expected {expected} calls, found {actual}"
        )))
    }
}
/// Record each named replay expectation independently.
pub(crate) fn verdict(checks: &mut OracleChecks, name: &str, matched: bool) {
    checks.check(
        name,
        matched
            .then_some(())
            .ok_or_else(|| ReplayError::new(format!("reference comparison {name} differs"))),
    );
}
/// Resolve measured input names against the public catalog.
pub(crate) fn relations(capture: &Capture) -> Result<Vec<Relation>, ReplayError> {
    let catalog_reader = ryo_relations::factory::new(Off);
    lines(capture, "requests.capture")?
        .map(|name| match catalog_reader.relation_named(name.into()) {
            RelationLookup::Found(relation) => Ok(relation),
            RelationLookup::NotARelation => Err(ReplayError::new(format!(
                "unknown captured relation {name}"
            ))),
        })
        .collect()
}
/// Decode ordered parent/child records from the reference tree.
pub(crate) fn edges(capture: &Capture) -> Result<Vec<[u32; 6]>, ReplayError> {
    lines(capture, "nodes.capture")?
        .map(|line| {
            let numbers = line
                .split('\t')
                .map(|word| {
                    word.parse::<u32>()
                        .map_err(|error| ReplayError::new(error.to_string()))
                })
                .collect::<Result<Vec<_>, _>>()?;
            numbers.try_into().map_err(|fields: Vec<u32>| {
                ReplayError::new(format!(
                    "expected six fields on a tree edge, got {}",
                    fields.len()
                ))
            })
        })
        .collect()
}

/// Replay workload for catalog.
pub(crate) struct CatalogReplay;
/// Prepared workload and output storage for one measured sample.
pub(crate) struct Input {
    /// Inputs decoded once, before timing.
    inputs: Vec<Relation>,
    /// Preallocated storage for observed answers.
    answers: Vec<&'static [Column]>,
}
impl<I: Instruments, W: CatalogServicePort + 'static> ReplayCase<I, W> for CatalogReplay {
    const OPERATION: OperationId = OperationId::new("relations.catalog");
    type Prepared = (W, Input);
    type Expected = Vec<Vec<String>>;
    type Output<'a> = &'a [&'static [Column]];
    fn prepare(
        capture: &Capture,
        kit: W,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = relations(capture)?;
        let expected: Vec<Vec<String>> = lines(capture, "columns.capture")?
            .map(|line| line.split(',').map(str::to_owned).collect())
            .collect();
        check_length(capture, <Self as ReplayCase<I, W>>::OPERATION, inputs.len())?;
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
            input_data.answers.push(worker.columns(input));
        }
        &input_data.answers
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let catalog_reader = ryo_relations::factory::new(Off);
        let equal = actual.iter().zip(expected).all(|(row, names)| {
            row.iter()
                .map(|&column| <&str>::from(catalog_reader.column_name(column)))
                .eq(names.iter().map(String::as_str))
        });
        verdict(
            checks,
            "ordered-column-names",
            actual.len() == expected.len() && equal,
        );
    }
}

/// Enumerate every column in catalog declaration order.
pub(crate) fn all_columns() -> Vec<Column> {
    let catalog_reader = ryo_relations::factory::new(Off);
    catalog_reader
        .all()
        .iter()
        .flat_map(|&relation| catalog_reader.columns(relation))
        .copied()
        .collect()
}
/// Price one `CatalogServicePort::name` per logical input.
pub(crate) fn catalog_name(bencher: Bencher<'_, '_>, size: u32) {
    let catalog_reader = ryo_relations::factory::new(Off);
    let inputs = catalog_reader.all();
    let workload = scheduled(inputs, size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(catalog_reader.name(*input));
        }
    });
}
/// Price one `CatalogServicePort::columns` per logical input.
pub(crate) fn catalog_columns(bencher: Bencher<'_, '_>, size: u32) {
    let catalog_reader = ryo_relations::factory::new(Off);
    let inputs = catalog_reader.all();
    let workload = scheduled(inputs, size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(catalog_reader.columns(*input));
        }
    });
}
/// Price one `CatalogServicePort::kinds` per logical input.
pub(crate) fn catalog_kinds(bencher: Bencher<'_, '_>, size: u32) {
    let catalog_reader = ryo_relations::factory::new(Off);
    let inputs = catalog_reader.all();
    let workload = scheduled(inputs, size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(catalog_reader.kinds(*input));
        }
    });
}
/// Price one `CatalogServicePort::number_of` per logical input.
pub(crate) fn catalog_number_of(bencher: Bencher<'_, '_>, size: u32) {
    let catalog_reader = ryo_relations::factory::new(Off);
    let inputs = catalog_reader.all();
    let workload = scheduled(inputs, size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(catalog_reader.number_of(*input));
        }
    });
}
/// Price one `CatalogServicePort::all` per logical input.
pub(crate) fn catalog_all(bencher: Bencher<'_, '_>, size: u32) {
    let catalog_reader = ryo_relations::factory::new(Off);
    let inputs = [()];
    let workload = scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let _input = std::hint::black_box(input);
            let _answer = std::hint::black_box(catalog_reader.all().len());
        }
    });
}
/// Price one `CatalogServicePort::column_name` per logical input.
pub(crate) fn catalog_column_name(bencher: Bencher<'_, '_>, size: u32) {
    let catalog_reader = ryo_relations::factory::new(Off);
    let inputs = all_columns();
    let workload = scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(catalog_reader.column_name(*input));
        }
    });
}
/// Price one `CatalogServicePort::relation_of` per logical input.
pub(crate) fn catalog_relation_of(bencher: Bencher<'_, '_>, size: u32) {
    let catalog_reader = ryo_relations::factory::new(Off);
    let inputs = all_columns();
    let workload = scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(catalog_reader.relation_of(*input));
        }
    });
}
/// Price one `CatalogServicePort::kind` per logical input.
pub(crate) fn catalog_kind(bencher: Bencher<'_, '_>, size: u32) {
    let catalog_reader = ryo_relations::factory::new(Off);
    let inputs = all_columns();
    let workload = scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(catalog_reader.kind(*input));
        }
    });
}
/// Price one `CatalogServicePort::relation_named` per logical input.
pub(crate) fn catalog_relation_named(bencher: Bencher<'_, '_>, size: u32) {
    let catalog_reader = ryo_relations::factory::new(Off);
    let inputs = catalog_reader
        .all()
        .iter()
        .map(|&relation| catalog_reader.name(relation))
        .chain(std::iter::once("missing relation".into()))
        .collect::<Vec<_>>();
    let workload = scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(catalog_reader.relation_named(*input));
        }
    });
}
/// Price one `CatalogServicePort::column_named` per logical input.
pub(crate) fn catalog_column_named(bencher: Bencher<'_, '_>, size: u32) {
    let catalog_reader = &ryo_relations::factory::new(Off);
    let inputs = catalog_reader
        .all()
        .iter()
        .flat_map(|&relation| {
            catalog_reader
                .columns(relation)
                .iter()
                .map(move |&column| (relation, catalog_reader.column_name(column)))
                .chain(std::iter::once((relation, "missing column".into())))
        })
        .collect::<Vec<_>>();
    let workload = scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(catalog_reader.column_named(input.0, input.1));
        }
    });
}
/// Price one `CatalogServicePort::host_cell_kind` per logical input.
pub(crate) fn catalog_host_cell_kind(bencher: Bencher<'_, '_>, size: u32) {
    let catalog_reader = ryo_relations::factory::new(Off);
    let inputs = [HostKind::File, HostKind::Number, HostKind::Text];
    // Verify the query-facing view against each hosted kind before timing the catalog.
    let reader = ryo_relations::factory::new(Off);
    assert_eq!(
        reader.typed_relation::<Function>(),
        Relation::Function,
        "typed function mapped to a different relation"
    );
    for kind in inputs {
        assert_eq!(
            reader.host_kind(kind),
            catalog_reader.host_cell_kind(kind),
            "hosted kind changed in the query projection"
        );
    }
    let workload = scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(catalog_reader.host_cell_kind(*input));
        }
    });
}

/// Smallest complete input block, containing all columns and one miss per relation.
pub(crate) const BASE_INPUTS: u16 = 578;

/// One immutable block traversed once at N and four times at 4N.
pub(crate) struct Scheduled<T> {
    /// All ordered requests for one native block.
    block: Vec<T>,
    /// Number of complete traversals at the selected size.
    repetitions: Range<u32>,
}
impl<T> Scheduled<T> {
    /// Walk one precomputed input sequence without generating inputs in the measured loop.
    pub(crate) fn inputs(&self) -> impl Iterator<Item = &T> {
        self.repetitions
            .clone()
            .flat_map(move |_| self.block.iter())
    }
}
/// Construct the smallest complete block before the timer starts.
pub(crate) fn scheduled<T>(values: &[T], count: u32) -> Scheduled<T>
where
    T: Copy,
{
    let width = usize::from(BASE_INPUTS);
    assert!(
        !values.is_empty() && values.len() <= width,
        "a base block must cover every input"
    );
    assert!(
        count > 0 && count.is_multiple_of(u32::from(BASE_INPUTS)),
        "a measurement must contain complete blocks"
    );
    Scheduled {
        block: values.iter().copied().cycle().take(width).collect(),
        repetitions: 0..count / u32::from(BASE_INPUTS),
    }
}

/// Resolve the requested relation, scope and tree reading.
pub(crate) struct ResolveReplay;
impl ResolveReplay {
    /// Select exactly the production point priced by this replay.
    pub(crate) const POINT: &'static str = "relations.catalog.resolve";
}
impl<W: CatalogServicePort + 'static> ReplayCase<RecordingKit, W> for ResolveReplay {
    const OPERATION: OperationId = OperationId::new(Self::POINT);
    type Prepared = (W, String);
    type Expected = String;
    type Output<'a> = SourceLookup;
    fn prepare(
        capture: &Capture,
        kit: W,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let single = |file| {
            let mut rows = lines(capture, file)?;
            check_length(capture, <Self as ReplayCase<RecordingKit, W>>::OPERATION, 1)?;
            let value = rows
                .next()
                .ok_or_else(|| ReplayError::new("missing source record"))?;
            if rows.next().is_some() || value.is_empty() {
                return Err(ReplayError::new("expected one nonempty source record"));
            }
            Ok(value.to_owned())
        };
        Ok(Preparation {
            prepared: (kit, single("input.capture")?),
            expected: single("sources.capture")?,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.0.resolve(state.1.as_str().into())
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verdict(
            checks,
            "resolved-sources",
            match actual {
                SourceLookup::Found(shape) => {
                    format!("{:?} {:?} {:?}", shape.relation, shape.scope, shape.reading)
                        == *expected
                }
                SourceLookup::Missing => false,
            },
        );
    }
}
