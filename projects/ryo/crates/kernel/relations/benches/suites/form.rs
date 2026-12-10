//! Project the captured requests through the original catalog descriptors.
use super::catalog::{check_length, verdict};
use super::catalog::{lines, relations};
use instrumentation::Instruments;
use ryo_relations::{Catalog as _, CatalogService, Relation, RowScope};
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
    Expansions::{Excluded, Included},
    NodeExtent::{Embedded, Own},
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
