//! Construct the observer-backed stop service.
use crate::builder::Work;
use crate::fixtures::Services;
use crate::tables::{Store, TestTable};
use divan::Bencher;
use instrumentation::{Instruments, Off};
use ryo_operators::kernel_prepare::interface::KernelPrepareServicePort;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::FileBuffers;
use ryo_operators::stops::concepts::decision::interface::DecisionServicePort as _;
use ryo_operators::stops::interface::StopsServicePort;
use ryo_operators::{
    compare::types::FunctionItems, operator_catalog::types::OperatorCall,
    operator_catalog::types::ProjectArguments, prepare::types::PlanInput, stops::types::StopAnswer,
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
                drop(std::hint::black_box(ryo_operators::stops::factory::new::<
                    Store,
                    _,
                    _,
                    _,
                >(
                    FunctionItems,
                    scan,
                    crate::builder::globs(&Off),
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
    let mut answer = || {
        work.worker
            .stopped(&work.plan, work.node, &mut work.input, &mut work.context)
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
pub(crate) struct StopsReplay<const BIND: bool>;
impl<
    Bind: FnOnce(I, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    I: Instruments,
    Policy: StopsServicePort<Store> + 'static,
    const BIND: bool,
> ReplayCase<I, (I, Words, (Tree, Bind), Policy)> for StopsReplay<BIND>
{
    const OPERATION: OperationId = OperationId::new(if BIND {
        "stop-bind-project"
    } else {
        "stop-project"
    });
    type Prepared = (Work<Tree, Words, D>, Policy, FileBuffers<Store>);
    type Expected = StopAnswer;
    type Output<'a>
        = StopAnswer
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: (I, Words, (Tree, Bind), Policy),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (tree, bind), policy) = kit;
        let services = bind(kit.clone(), &tree, dictionaries.clone());
        let file_tree = (tree, services);
        let result = crate::fixtures::prepare(
            file_tree,
            dictionaries,
            capture,
            kit,
            true,
            <Self as ReplayCase<I, (I, Words, (Tree, Bind), Policy)>>::OPERATION,
        )?;
        let answer = if result.expected.rows == 0 {
            return Err(crate::fixtures::err(
                "the reference projection must have emitted rows",
            ));
        } else {
            StopAnswer::Proceed
        };
        Ok(Preparation {
            prepared: (result.prepared, policy, FileBuffers::from(Store::default())),
            expected: answer,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let (work, policy, buffers) = state;
        policy
            .for_file(buffers, &work.input, &mut work.context)
            .stopped(&work.plan, work.node)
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

impl<const BIND: bool> Counterexample<StopsReplay<BIND>> for StopAnswer {
    fn change(&mut self) -> Result<(), ReplayError> {
        *self = match self {
            Self::Empty => Self::Proceed,
            Self::Proceed => Self::Empty,
        };
        Ok(())
    }
}
