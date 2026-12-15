//! Compile a structural query over the captured edge tree, observing which stages succeed.
use super::{
    operator_catalog::PrefixInput,
    prefix,
    prefix_observed::{self, Counts},
};
use crate::{
    builder,
    fixtures::{self, Oracle, Services},
    tables::{Store, TestTable},
};
use ryo_operators::{
    kernel_prepare::interface::KernelPrepareServicePort,
    operator_catalog::errors::OperatorFault,
    prepare::concepts::logical_program::interface::LogicalProgramServicePort,
    run::{interface::RunServicePort, types::NodeTable},
};
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_tree::tree_read::interface::TreeReadServicePort;

/// Observe one compilation without adding counters to the historical timings.
pub(crate) struct StagesReplay;
impl<
    Bind: FnOnce(ComponentKit, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
> ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))> for StagesReplay
{
    const OPERATION: OperationId = OperationId::new("prepare.structural-prefix");
    type Prepared = (
        PrefixInput,
        ComponentKit,
        Words,
        Option<(Tree, Services<K, D, G>)>,
    );
    type Expected = Oracle;
    type Output<'a> = (Result<NodeTable<TestTable>, OperatorFault>, Counts);
    fn prepare(
        capture: &Capture,
        (kit, words, (mut file, bind)): (RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (input, expected) = prefix::prefix_fixture(
            capture,
            <Self as ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))>>::OPERATION,
        )?;
        input.populate(&mut file);
        let kit =
            kit.at_point("ryo_operators::prepare::concepts::prefix::service::compile_program");
        let services = bind(kit.clone(), &file, words.clone());
        Ok(Preparation {
            prepared: (input, kit, words, Some((file, services))),
            expected,
        })
    }
    fn run((input, kit, words, slot): &mut Self::Prepared) -> Self::Output<'_> {
        let counts = Counts::default();
        let result = (|| {
            let file = slot.take().ok_or(OperatorFault::NotRun)?;
            let compiler = prefix_observed::compiler(kit.clone(), words.clone(), &counts);
            let mut work =
                prefix::compile_with(file, words.clone(), input, kit.clone(), compiler, true)?;
            prefix::activate_prefix(&mut work);
            builder::execute(&mut work)
        })();
        (result, counts)
    }
    fn verify<'a>(expected: &Oracle, (actual, counts): Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        counts.verify(checks);
        fixtures::verify(expected, actual, checks);
    }
}
