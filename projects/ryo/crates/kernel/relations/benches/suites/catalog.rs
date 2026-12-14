//! The actual sequence of table-schema requests during frozen Django analysis.
use instrumentation::Instruments;
use ryo_relations::{
    CatalogService,
    catalog::interface::Catalog as _,
    catalog::types::{Column, Relation, RelationLookup},
};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::path::{Path, PathBuf};

/// Directory holding the standard four-corpus catalog fixtures.
pub(crate) fn subject_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/catalog")
}
/// Decode one authenticated payload as newline-delimited records.
pub(crate) fn lines<'a>(
    capture: &'a Capture,
    path: &str,
) -> Result<std::str::Lines<'a>, ReplayError> {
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
    lines(capture, "requests.capture")?
        .map(|name| match CatalogService.relation_named(name.into()) {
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
impl<I: Instruments> ReplayCase<I> for CatalogReplay {
    const OPERATION: OperationId = OperationId::new("relations.catalog");
    type Prepared = Input;
    type Expected = Vec<Vec<String>>;
    type Output<'a> = &'a [&'static [Column]];
    fn prepare(
        capture: &Capture,
        _kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = relations(capture)?;
        let expected: Vec<Vec<String>> = lines(capture, "columns.capture")?
            .map(|line| line.split(',').map(str::to_owned).collect())
            .collect();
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
            state.answers.push(CatalogService.columns(input));
        }
        &state.answers
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let equal = actual.iter().zip(expected).all(|(row, names)| {
            row.iter()
                .map(|&column| <&str>::from(CatalogService.column_name(column)))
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
    CatalogService
        .all()
        .iter()
        .flat_map(|&relation| CatalogService.columns(relation))
        .copied()
        .collect()
}
/// Price one `Catalog::name` per logical input.
pub(crate) fn catalog_name(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = CatalogService.all();
    let workload = scheduled(inputs, size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(CatalogService.name(*input));
        }
    });
}
/// Price one `Catalog::columns` per logical input.
pub(crate) fn catalog_columns(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = CatalogService.all();
    let workload = scheduled(inputs, size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(CatalogService.columns(*input));
        }
    });
}
/// Price one `Catalog::kinds` per logical input.
pub(crate) fn catalog_kinds(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = CatalogService.all();
    let workload = scheduled(inputs, size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(CatalogService.kinds(*input));
        }
    });
}
/// Price one `Catalog::number_of` per logical input.
pub(crate) fn catalog_number_of(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = CatalogService.all();
    let workload = scheduled(inputs, size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(CatalogService.number_of(*input));
        }
    });
}
/// Price one `Catalog::all` per logical input.
pub(crate) fn catalog_all(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = [()];
    let workload = scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let _input = std::hint::black_box(input);
            let _answer = std::hint::black_box(CatalogService.all().len());
        }
    });
}
/// Price one `Catalog::column_name` per logical input.
pub(crate) fn catalog_column_name(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = all_columns();
    let workload = scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(CatalogService.column_name(*input));
        }
    });
}
/// Price one `Catalog::relation_of` per logical input.
pub(crate) fn catalog_relation_of(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = all_columns();
    let workload = scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(CatalogService.relation_of(*input));
        }
    });
}
/// Price one `Catalog::kind` per logical input.
pub(crate) fn catalog_kind(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = all_columns();
    let workload = scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(CatalogService.kind(*input));
        }
    });
}
/// Price one `Catalog::relation_named` per logical input.
pub(crate) fn catalog_relation_named(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = CatalogService
        .all()
        .iter()
        .map(|&relation| CatalogService.name(relation))
        .chain(std::iter::once("missing relation".into()))
        .collect::<Vec<_>>();
    let workload = scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(CatalogService.relation_named(*input));
        }
    });
}
/// Price one `Catalog::column_named` per logical input.
pub(crate) fn catalog_column_named(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = CatalogService
        .all()
        .iter()
        .flat_map(|&relation| {
            CatalogService
                .columns(relation)
                .iter()
                .map(move |&column| (relation, CatalogService.column_name(column)))
                .chain(std::iter::once((relation, "missing column".into())))
        })
        .collect::<Vec<_>>();
    let workload = scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(CatalogService.column_named(input.0, input.1));
        }
    });
}
/// Price one `Catalog::host_cell_kind` per logical input.
pub(crate) fn catalog_host_cell_kind(bencher: divan::Bencher<'_, '_>, size: u32) {
    let inputs = [
        ryo_relations::description::types::HostKind::File,
        ryo_relations::description::types::HostKind::Number,
        ryo_relations::description::types::HostKind::Text,
    ];
    // Verify the query-facing view against each hosted kind before timing the catalog.
    let reader = CatalogReader::new(CatalogService, instrumentation::Off);
    for kind in inputs {
        assert_eq!(
            reader.host_kind(kind),
            CatalogService.host_cell_kind(kind),
            "hosted kind changed in the query projection"
        );
    }
    let workload = scheduled(inputs.as_ref(), size);
    bencher.bench_local(|| {
        for input in workload.inputs() {
            let input = std::hint::black_box(input);
            let _answer = std::hint::black_box(CatalogService.host_cell_kind(*input));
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
    repetitions: std::ops::Range<u32>,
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

use ryo_relations::catalog::interface::ResolveCatalog as _;
use ryo_relations::catalog::service::CatalogReader;
use ryo_relations::catalog::types::SourceLookup;
use ryo_replay::{ComponentKit, RecordingKit};

/// Resolve the requested relation, scope and tree reading.
pub(crate) struct ResolveReplay;
impl ReplayCase<RecordingKit> for ResolveReplay {
    const OPERATION: OperationId = OperationId::new("relations.catalog.resolve");
    type Prepared = (CatalogReader<CatalogService, ComponentKit>, String);
    type Expected = String;
    type Output<'a> = SourceLookup;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let single = |file| {
            let mut rows = lines(capture, file)?;
            check_length(capture, Self::OPERATION, 1)?;
            let value = rows
                .next()
                .ok_or_else(|| ReplayError::new("missing source record"))?;
            if rows.next().is_some() || value.is_empty() {
                return Err(ReplayError::new("expected one nonempty source record"));
            }
            Ok(value.to_owned())
        };
        Ok(Preparation {
            prepared: (
                CatalogReader::new(CatalogService, kit.at_point("relations.catalog.resolve")),
                single("input.capture")?,
            ),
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
