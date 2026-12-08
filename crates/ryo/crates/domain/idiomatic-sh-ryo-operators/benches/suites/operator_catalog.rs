//! Catalog construction, name lookup and admitted output shapes.
use crate::test_operations::{calls, schema};
use instrumentation::Off;
use ryo_operators::{self as ops, OperatorCatalog as _};
/// Construct the operation catalog.
pub(crate) fn catalog_new(bencher: divan::Bencher<'_, '_>, size: u32) {
    bencher.bench_local(|| {
        crate::suites::repeat(size, || {
            ops::OperatorCatalogService::new(std::hint::black_box(Off))
        });
    });
}
/// Read the catalog’s operator roster.
pub(crate) fn catalog_operators(bencher: divan::Bencher<'_, '_>, size: u32) {
    let catalog = ops::OperatorCatalogService::new(Off);
    bencher.bench_local(|| crate::suites::repeat(size, || catalog.operators()));
}
/// Read the authored spelling of each operator.
pub(crate) fn catalog_word(bencher: divan::Bencher<'_, '_>, size: u32) {
    let catalog = ops::OperatorCatalogService::new(Off);
    let words = catalog.operators();
    bencher.bench_local(|| {
        for (word, _) in words.iter().copied().cycle().zip(0..size) {
            let _answer = std::hint::black_box(catalog.word(std::hint::black_box(word)));
        }
    });
}
/// Look up operators by their authored spellings.
pub(crate) fn catalog_find(bencher: divan::Bencher<'_, '_>, size: u32) {
    let catalog = ops::OperatorCatalogService::new(Off);
    let words = catalog
        .operators()
        .iter()
        .map(|word| <&str>::from(catalog.word(*word)))
        .collect::<Vec<_>>();
    bencher.bench_local(|| {
        for (word, _) in words.iter().cycle().zip(0..size) {
            let _answer = std::hint::black_box(catalog.find(std::hint::black_box(*word).into()));
        }
    });
}
/// Resolve typed calls to operator names.
pub(crate) fn catalog_name(bencher: divan::Bencher<'_, '_>, size: u32) {
    let catalog = ops::OperatorCatalogService::new(Off);
    let calls = calls();
    bencher.bench_local(|| {
        for (call, _) in calls.iter().cycle().zip(0..size) {
            let _answer = std::hint::black_box(catalog.name(std::hint::black_box(call)));
        }
    });
}
/// Read input ordinals in authored order.
pub(crate) fn catalog_inputs(bencher: divan::Bencher<'_, '_>, size: u32) {
    let catalog = ops::OperatorCatalogService::new(Off);
    let calls = calls();
    bencher.bench_local(|| {
        for (call, _) in calls.iter().cycle().zip(0..size) {
            drop(std::hint::black_box(
                catalog.inputs(std::hint::black_box(call)),
            ));
        }
    });
}
/// Derive output fields for the full typed roster.
pub(crate) fn catalog_shape(bencher: divan::Bencher<'_, '_>, size: u32) {
    let catalog = ops::OperatorCatalogService::new(Off);
    let schema = schema();
    let calls = calls();
    let joined = calls
        .iter()
        .map(|call| {
            let count = if matches!(call, ops::OperatorCall::Base(_)) {
                1
            } else {
                catalog.inputs(call).0.len()
            };
            (call, vec![&schema; count])
        })
        .collect::<Vec<_>>();
    for (call, shapes) in &joined {
        drop(crate::suites::checked(
            catalog.shape(call, shapes),
            "registered catalog shape",
        ));
    }
    bencher.bench_local(|| {
        for ((call, shapes), _) in joined.iter().cycle().zip(0..size) {
            drop(std::hint::black_box(crate::suites::checked(
                catalog.shape(std::hint::black_box(call), shapes),
                "validated catalog shape",
            )));
        }
    });
}

use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};

/// Resolve the output layout from the original projection's source names and selected ordinals.
pub(crate) struct CatalogReplay;
impl<I: Instruments> ReplayCase<I> for CatalogReplay {
    const OPERATION: OperationId = OperationId::new("catalog-project-shape");
    type Prepared = (
        ops::OperatorCatalogService<I>,
        ops::OperatorCall,
        Vec<ryo_table::Shape>,
    );
    type Expected = crate::suites::Oracle;
    type Output<'a>
        = Result<ryo_table::Shape, ops::OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = crate::suites::invocation(capture, true, <Self as ReplayCase<I>>::OPERATION)?;
        Ok(Preparation {
            prepared: (
                ops::OperatorCatalogService::new(kit),
                data.call,
                data.shapes,
            ),
            expected: data.oracle,
        })
    }
    fn run((catalog, call, shapes): &mut Self::Prepared) -> Self::Output<'_> {
        catalog.shape(call, &shapes.iter().collect::<Vec<_>>())
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        crate::suites::verify_shape(expected, actual, checks);
    }
}
