//! Construct the observer-backed stop service.
use crate::builder::Work;
use crate::fixtures::Services;
use crate::tables::{Store, TestTable};
use divan::Bencher;
use instrumentation::{Instruments, Off};
use ryo_operators::kernel_prepare::interface::KernelPrepareServicePort;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::{
    FunctionItems, OperatorCall, PlanInput, ProjectArguments, StopAnswer, Stops as _, StopsService,
};
use ryo_replay::{
    Capture, Counterexample, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_tree::tree_read::interface::TreeReadServicePort;
/// Construct the stop service with its observer.
pub(crate) fn stops_new(bencher: Bencher<'_, '_>, size: u32) {
    let prefix = crate::builder::prefix(Off, &crate::builder::empty_tree());
    bencher
        .with_inputs(|| {
            vec![
                prefix.clone();
                crate::fixtures::checked(usize::try_from(size), "bounded growth fixture")
            ]
        })
        .bench_local_refs(|prefixes| {
            for scan in prefixes.drain(..) {
                drop(std::hint::black_box(StopsService::new(
                    FunctionItems::all(),
                    scan,
                    std::hint::black_box(Off),
                )));
            }
        });
}

/// Observe known-empty and present producers through the same public stop service.
pub(crate) fn stopped(bencher: Bencher<'_, '_>, size: u32, empty: bool) {
    let call = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec!["node".to_owned().into()],
    });
    let schema = crate::test_operations::schema();
    let row = [0; 10];
    let populated = [row.as_slice()];
    let data = TestTable::from_rows(&schema, if empty { &[] } else { &populated });
    let ext = [PlanInput::Relation(0.into())];
    let node = [PlanInput::Node(0.into())];
    let mut work = crate::fixtures::checked(
        crate::builder::restore_graph(
            crate::builder::empty_tree(),
            ryo_symbols::factory::new(Off),
            &[(&call, &ext), (&call, &node)],
            &[schema],
            vec![data],
            Off,
        ),
        "two projections bind",
    );
    drop(crate::fixtures::checked(
        crate::builder::at(&mut work, 0.into()),
        "driver publishes producer rows",
    ));
    let service = StopsService::new(
        FunctionItems::all(),
        crate::builder::prefix(Off, &work.input.tree),
        Off,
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
            StopAnswer::Empty
        } else {
            StopAnswer::Proceed
        },
        "stop decision agrees with the producer rows"
    );
    bencher.bench_local(|| crate::fixtures::repeat(size, &mut answer));
}
/// Read the stop decision for a known empty source.
pub(crate) fn stops_empty(bencher: Bencher<'_, '_>, size: u32) {
    stopped(bencher, size, true);
}
/// Read the stop decision for a populated source.
pub(crate) fn stops_proceed(bencher: Bencher<'_, '_>, size: u32) {
    stopped(bencher, size, false);
}

/// The original projection produced fifteen rows, so its source must pass admission.
pub(crate) struct StopsReplay;
impl<
    Bind: FnOnce(I, &Tree, Words) -> Services<K, D>,
    K: KernelPrepareServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    I: Instruments,
> ReplayCase<I, (I, Words, (Tree, Bind))> for StopsReplay
{
    const OPERATION: OperationId = OperationId::new("stop-project");
    type Prepared = (StopsService<I, D::Prefix>, Work<Tree, Words, D>);
    type Expected = StopAnswer;
    type Output<'a>
        = StopAnswer
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: (I, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (tree, bind)) = kit;
        let services = bind(kit.clone(), &tree, dictionaries.clone());
        let prefix = services.driver.prefix().clone();
        let file_tree = (tree, services);
        let result = crate::fixtures::prepare(
            file_tree,
            dictionaries.clone(),
            capture,
            kit.clone(),
            true,
            <Self as ReplayCase<I, (I, Words, (Tree, Bind))>>::OPERATION,
        )?;
        let answer = if result.expected.rows == 0 {
            return Err(crate::fixtures::err(
                "the reference projection must have emitted rows",
            ));
        } else {
            StopAnswer::Proceed
        };
        Ok(Preparation {
            prepared: (
                StopsService::new(FunctionItems::all(), prefix, kit),
                result.prepared,
            ),
            expected: answer,
        })
    }
    fn run((service, work): &mut Self::Prepared) -> Self::Output<'_> {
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

impl Counterexample<StopsReplay> for StopAnswer {
    fn change(&mut self) -> Result<(), ReplayError> {
        *self = match self {
            Self::Empty => Self::Proceed,
            Self::Proceed => Self::Empty,
        };
        Ok(())
    }
}
