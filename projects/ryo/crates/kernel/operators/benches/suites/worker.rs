//! Time graph selection and verify the resulting codec and matcher against captured rows.
use super::operator_catalog::PrefixInput;
use super::prefix;
use crate::fixtures::Oracle;
use crate::tables::TestTable;
use ryo_operators::worker::interface::WorkerServicePort;
use ryo_operators::{
    operator_catalog::errors::OperatorFault,
    prepare::concepts::snapshot::interface::SnapshotServicePort as _,
    prepare::concepts::snapshot::types::PreparedRestoreFault, run::types::NodeTable,
};
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_tree::tree_read::interface::TreeReadServicePort;

/// Both selections must cooperate on the same real program. Each replay records one construction.
pub(crate) struct WorkerReplay<const PREFIX: bool>;

/// Bind the syntax lookup before either selected graph is constructed.
pub(crate) fn bind<Tree>(kit: ComponentKit, tree: &Tree) -> impl WorkerServicePort + use<Tree>
where
    Tree: TreeReadServicePort,
{
    crate::builder::worker(kit, tree.lookup().clone())
}

impl<
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    Worker: WorkerServicePort + 'static,
    Bind: Fn(ComponentKit, &Tree) -> Worker,
    const PREFIX: bool,
> ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))> for WorkerReplay<PREFIX>
{
    const OPERATION: OperationId = if PREFIX {
        OperationId::new("worker.prefix")
    } else {
        OperationId::new("worker.snapshots")
    };
    type Prepared = (
        PrefixInput,
        ComponentKit,
        Words,
        Option<(Tree, Worker, Worker)>,
    );
    type Expected = Oracle;
    type Output<'a> = Result<Result<NodeTable<TestTable>, OperatorFault>, PreparedRestoreFault>;

    fn prepare(
        capture: &Capture,
        (kit, words, (mut tree, bind)): (RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (input, expected) = prefix::prefix_fixture(
            capture,
            <Self as ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))>>::OPERATION,
        )?;
        input.populate(&mut tree);
        let observer = kit.at_point(if PREFIX {
            "ryo_operators::worker::service::prefix"
        } else {
            "ryo_operators::worker::service::snapshots"
        });
        let scanner = bind(observer.clone(), &tree);
        let codec = bind(observer.clone(), &tree);
        Ok(Preparation {
            prepared: (input, observer, words, Some((tree, scanner, codec))),
            expected,
        })
    }

    fn run((input, kit, words, slot): &mut Self::Prepared) -> Self::Output<'_> {
        let Some((tree, scanner, codec)) = slot.take() else {
            return Ok(Err(OperatorFault::NotRun));
        };
        let prefix = scanner.prefix();
        let snapshots = codec.snapshots();
        let services = crate::fixtures::with_prefix(kit.clone(), prefix, words.clone());
        let mut work =
            match prefix::compile_prefix((tree, services), words.clone(), input, kit.clone()) {
                Ok(work) => work,
                Err(fault) => return Ok(Err(fault)),
            };
        let saved = snapshots.snapshot_prepared(&work.plan);
        work.plan = snapshots.restore_prepared(saved)?;
        prefix::activate_prefix(&mut work);
        Ok(crate::builder::execute(&mut work))
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => crate::fixtures::verify(expected, rows, checks),
            Err(fault) => checks.check("restore", Err(crate::fixtures::err(format!("{fault:?}")))),
        }
    }
}
