//! Construct the observer-backed stop service.
/// Construct the stop service with its observer.
pub(crate) fn stops_new(bencher: divan::Bencher<'_, '_>, size: u32) {
    let prefix = crate::builder::prefix(instrumentation::Off, &crate::builder::empty_tree());
    bencher
        .with_inputs(|| {
            vec![
                prefix.clone();
                crate::fixtures::checked(usize::try_from(size), "bounded growth fixture")
            ]
        })
        .bench_local_refs(|prefixes| {
            for scan in prefixes.drain(..) {
                drop(std::hint::black_box(ryo_operators::StopsService::new(
                    ryo_operators::FunctionItems::all(),
                    scan,
                    std::hint::black_box(instrumentation::Off),
                )));
            }
        });
}

/// Observe known-empty and present producers through the same public stop service.
pub(crate) fn stopped(bencher: divan::Bencher<'_, '_>, size: u32, empty: bool) {
    use ryo_operators::{self as ops, Stops as _};
    let call = ops::OperatorCall::Project(ops::ProjectArguments {
        from: 0.into(),
        columns: vec!["node".to_owned().into()],
    });
    let schema = crate::test_operations::schema();
    let row = [0; 10];
    let populated = [row.as_slice()];
    let data = crate::tables::TestTable::from_rows(&schema, if empty { &[] } else { &populated });
    let ext = [ops::PlanInput::Relation(0.into())];
    let node = [ops::PlanInput::Node(0.into())];
    let mut work = crate::fixtures::checked(
        crate::builder::restore_graph(
            crate::builder::empty_tree(),
            ryo_symbols::factory::new(instrumentation::Off),
            &[(&call, &ext), (&call, &node)],
            &[schema],
            vec![data],
            instrumentation::Off,
        ),
        "two projections bind",
    );
    drop(crate::fixtures::checked(
        crate::builder::at(&mut work, 0.into()),
        "driver publishes producer rows",
    ));
    let service = ops::StopsService::new(
        ryo_operators::FunctionItems::all(),
        crate::builder::prefix(instrumentation::Off, &work.input.tree),
        instrumentation::Off,
    );
    let mut answer = || {
        service.stopped(
            &work.plan,
            work.node,
            &mut work.worker,
            &mut work.input,
            &mut work.context,
        )
    };
    assert_eq!(
        answer(),
        if empty {
            ops::StopAnswer::Empty
        } else {
            ops::StopAnswer::Proceed
        },
        "stop decision agrees with the producer rows"
    );
    bencher.bench_local(|| crate::fixtures::repeat(size, &mut answer));
}
/// Read the stop decision for a known empty source.
pub(crate) fn stops_empty(bencher: divan::Bencher<'_, '_>, size: u32) {
    stopped(bencher, size, true);
}
/// Read the stop decision for a populated source.
pub(crate) fn stops_proceed(bencher: divan::Bencher<'_, '_>, size: u32) {
    stopped(bencher, size, false);
}

use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};

/// The original projection produced fifteen rows, so its source must pass admission.
pub(crate) struct StopsReplay;
impl<
    Prefix: ryo_operators::prefix::interface::PrefixServicePort + 'static,
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
    Words: ryo_symbols::intern::interface::InternServicePort,
    I: Instruments,
> ReplayCase<I, (I, Words, (Tree, Prefix))> for StopsReplay
{
    const OPERATION: OperationId = OperationId::new("stop-project");
    type Prepared = (
        ryo_operators::StopsService<I, Prefix>,
        crate::builder::Work<I, Tree, Words, Prefix>,
    );
    type Expected = ryo_operators::StopAnswer;
    type Output<'a>
        = ryo_operators::StopAnswer
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: (I, Words, (Tree, Prefix)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, file_tree) = kit;
        let prefix = file_tree.1.clone();
        let result = crate::fixtures::prepare(
            file_tree,
            dictionaries.clone(),
            capture,
            kit.clone(),
            true,
            <Self as ReplayCase<I, (I, Words, (Tree, Prefix))>>::OPERATION,
        )?;
        let answer = if result.expected.rows == 0 {
            return Err(crate::fixtures::err(
                "the reference projection must have emitted rows",
            ));
        } else {
            ryo_operators::StopAnswer::Proceed
        };
        Ok(Preparation {
            prepared: (
                ryo_operators::StopsService::new(ryo_operators::FunctionItems::all(), prefix, kit),
                result.prepared,
            ),
            expected: answer,
        })
    }
    fn run((service, work): &mut Self::Prepared) -> Self::Output<'_> {
        use ryo_operators::Stops as _;
        service.stopped(
            &work.plan,
            work.node,
            &mut work.worker,
            &mut work.input,
            &mut work.context,
        )
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "original-nonempty-source-proceeds",
            if &actual == expected {
                Ok(())
            } else {
                Err(crate::fixtures::err("nonempty original was stopped"))
            },
        );
    }
}

impl ryo_replay::Counterexample<StopsReplay> for ryo_operators::StopAnswer {
    fn change(&mut self) -> Result<(), ReplayError> {
        *self = match self {
            Self::Empty => Self::Proceed,
            Self::Proceed => Self::Empty,
        };
        Ok(())
    }
}
