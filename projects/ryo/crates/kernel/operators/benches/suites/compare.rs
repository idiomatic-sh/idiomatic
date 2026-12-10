//! Price literal binding, alternative globs, and evaluation of a prebound predicate.
use divan::Bencher;
use instrumentation::Off;
use ryo_operators::{Compare as _, CompareService, Function, compare::service::holds};
use std::hint::black_box;

/// Construct a scalar comparison service with instrumentation off.
pub(crate) fn compare_new(bencher: Bencher<'_, '_>, size: u32) {
    bencher.bench_local(|| crate::suites::repeat(size, || CompareService::new(black_box(Off))));
}
/// Compile the authored regular expression.
pub(crate) fn compare_bind(bencher: Bencher<'_, '_>, size: u32) {
    let service = CompareService::new(Off);
    bencher.bench_local(|| {
        crate::suites::repeat(size, || {
            crate::suites::checked(
                service.bind(
                    Function::Matches,
                    black_box(br"(?i)noqa:\s*E722".as_slice()).into(),
                ),
                "registered expression binds",
            )
        });
    });
}
/// Bind two alternative file patterns.
pub(crate) fn compare_bind_globs(bencher: Bencher<'_, '_>, size: u32) {
    let service = CompareService::new(Off);
    let patterns = [
        "django/{db,utils}/**".to_owned().into(),
        "*/tests/*.py".to_owned().into(),
    ];
    bencher.bench_local(|| {
        crate::suites::repeat(size, || {
            crate::suites::checked(
                service.bind_globs(black_box(&patterns)),
                "registered path globs bind",
            )
        });
    });
}
/// Evaluate alternating paths against prebound patterns.
pub(crate) fn compare_holds(bencher: Bencher<'_, '_>, size: u32) {
    let service = CompareService::new(Off);
    let patterns = [
        "django/{db,utils}/**".to_owned().into(),
        "*/tests/*.py".to_owned().into(),
    ];
    let bound = crate::suites::checked(service.bind_globs(&patterns), "registered path globs bind");
    let paths = [
        b"django/db/models/query.py".as_slice(),
        b"django/contrib/admin/__init__.py".as_slice(),
    ];
    bencher.bench_local(|| {
        for (text, _) in paths.iter().cycle().zip(0..size) {
            let _answer = black_box(holds(black_box(&bound), black_box(*text).into()));
        }
    });
}

use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};

/// The original affix contract's positive and negative cases, priced against build 139.
pub(crate) struct CompareReplay;

impl<I: Instruments> ReplayCase<I> for CompareReplay {
    const OPERATION: OperationId = OperationId::new("compare-prefix");
    type Prepared = (CompareService<I>, Vec<[String; 3]>);
    type Expected = Vec<(String, bool)>;
    type Output<'a>
        = Result<Vec<(String, bool)>, ryo_operators::OperatorFault>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let rows: Vec<[String; 3]> =
            serde_json::from_slice(capture.file("input.capture")?).map_err(crate::suites::err)?;
        let expected = std::str::from_utf8(capture.file("expected.capture")?)
            .map_err(crate::suites::err)?
            .lines()
            .map(|line| {
                let (name, result) = line
                    .split_once('\t')
                    .ok_or_else(|| crate::suites::err("bad original scalar answer"))?;
                Ok((
                    name.to_owned(),
                    result.parse::<bool>().map_err(crate::suites::err)?,
                ))
            })
            .collect::<Result<Vec<_>, ReplayError>>()?;
        if u64::try_from(rows.len()).map_err(crate::suites::err)?
            != capture.operation_count(<Self as ReplayCase<I>>::OPERATION)?
            || expected.len() != rows.len()
        {
            return Err(crate::suites::err("original scalar case count differs"));
        }
        Ok(Preparation {
            prepared: (CompareService::new(kit), rows),
            expected,
        })
    }
    fn run((service, rows): &mut Self::Prepared) -> Self::Output<'_> {
        rows.iter()
            .map(|[name, left, right]| {
                let bound = service.bind(Function::StartsWith, right.as_bytes().into())?;
                Ok((
                    name.clone(),
                    holds(&bound, left.as_bytes().into()) == ryo_operators::PredicateOutcome::Holds,
                ))
            })
            .collect()
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Err(fault) => checks.check("bind-original-prefixes", Err(crate::suites::err(fault))),
            Ok(rows) => {
                checks.check(
                    "original-answer-count",
                    if rows.len() == expected.len() {
                        Ok(())
                    } else {
                        Err(crate::suites::err("scalar result length differs"))
                    },
                );
                for (want, got) in expected.iter().zip(rows) {
                    checks.check(
                        &want.0,
                        if want == &got {
                            Ok(())
                        } else {
                            Err(crate::suites::err(
                                "answer differs from the original executor",
                            ))
                        },
                    );
                }
            }
        }
    }
}
