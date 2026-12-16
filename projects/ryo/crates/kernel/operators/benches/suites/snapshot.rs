//! Verify a restored graph against the captured prefix output.
use super::prefix::{self, PrefixTarget};
use crate::builder::Work;
use crate::fixtures::{Oracle, Services};
use crate::tables::{Store, TestTable};
use crate::{builder, fixtures};
use ryo_operators::kernel_prepare::interface::KernelPrepareServicePort;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::NodeTable;
use ryo_operators::snapshot::interface::SnapshotServicePort;
use ryo_operators::snapshot::types::PreparedRestoreFault;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::marker::PhantomData;

/// Extract a compiled graph, reconstruct it and check the restored graph's actual rows.
pub(crate) struct SnapshotReplay<T>(PhantomData<T>);
impl<
    Bind: FnOnce(ComponentKit, &Tree, Words) -> Services<K, D, G>,
    S: SnapshotServicePort + 'static,
    F: FnOnce(ComponentKit) -> S,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    T: PrefixTarget,
> ReplayCase<RecordingKit, ((RecordingKit, Words, (Tree, Bind)), F)> for SnapshotReplay<T>
{
    const OPERATION: OperationId = T::OPERATION;
    type Prepared = (Work<Tree, Words, D>, S);
    type Expected = Oracle;
    type Output<'a> = Result<Result<NodeTable<TestTable>, OperatorFault>, PreparedRestoreFault>;
    fn prepare(
        capture: &Capture,
        kit: ((RecordingKit, Words, (Tree, Bind)), F),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let ((kit, dictionaries, (file, bind)), snapshots) = kit;
        let (input, expected) = prefix::prefix_fixture(
            capture,
            <Self as ReplayCase<RecordingKit, ((RecordingKit, Words, (Tree, Bind)), F)>>::OPERATION,
        )?;
        let mut file = file;
        input.populate(&mut file);
        let observer = kit.at_point(T::POINT);
        let services = bind(observer.clone(), &file, dictionaries.clone());
        let file_tree = (file, services);
        let work =
            prefix::compile_prefix(file_tree, dictionaries.clone(), &input, observer.clone())
                .map_err(fixtures::err)?;
        Ok(Preparation {
            prepared: (work, snapshots(observer)),
            expected,
        })
    }
    fn run((work, snapshots): &mut Self::Prepared) -> Self::Output<'_> {
        let snapshot = snapshots.snapshot_prepared(&work.plan);
        work.plan = snapshots.restore_prepared(snapshot)?;
        super::prefix_pass::activate_prefix(work);
        Ok(builder::execute(work))
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => fixtures::verify(expected, rows, checks),
            Err(fault) => checks.check("restore", Err(fixtures::err(format!("{fault:?}")))),
        }
    }
}
