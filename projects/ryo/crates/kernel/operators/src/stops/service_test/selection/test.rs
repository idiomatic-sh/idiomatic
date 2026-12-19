//! A caller can rule out a specific file independently of the provider.
use super::super::super::interface::StopsServicePort;
use crate::compare::types::Function;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::frame_owner::interface::FrameOwnerServicePort as _;
use crate::frame_owner::types::FrameLoan;
use crate::operator_catalog::types::OperatorName;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix::interface::PrefixServicePort;
use crate::prepare::types::PreparedProgram;
use crate::run::types::FileBuffers;
use crate::run::types::RunPhase;
use crate::scalar_selection::service_test::Remap;
use crate::steps::types::PlanNodeId;
use crate::stop_file::interface::StopFileServicePort;
use crate::stops::concepts::decision::interface::DecisionServicePort;
use crate::stops::types::StopAnswer;
use crate::test_tables::Store;
use instrumentation::Off;
use ryo_table::table::types::CellWord;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use ryo_tree::tree_read::types::Presence;

#[derive(Clone, Debug, PartialEq, Eq)]
struct ExcludedFile {
    file: CellWord,
    vocabulary: Remap,
}

impl DecisionServicePort for ExcludedFile {
    type Selection = Remap;
    type Policy = Self;
    fn decision_policy(&self) -> &Self {
        self
    }
    type File<'a, Prefix, S, P, R>
        = FileDecision
    where
        Self: 'a,
        Prefix: PrefixServicePort + 'a,
        S: WorkerTablesServicePort + 'a,
        P: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
}

struct FileDecision(StopAnswer);

impl<Prefix, S: WorkerTablesServicePort, P: PlanInputsServicePort<S>, R>
    From<(
        &ExcludedFile,
        &Prefix,
        FrameLoan<&mut FileBuffers<S>>,
        &P,
        &mut R,
    )> for FileDecision
{
    fn from(
        (policy, _, _, inputs, _): (
            &ExcludedFile,
            &Prefix,
            FrameLoan<&mut FileBuffers<S>>,
            &P,
            &mut R,
        ),
    ) -> Self {
        match inputs.phase() {
            RunPhase::File(file) if file == policy.file => Self(StopAnswer::Empty),
            RunPhase::File(_) | RunPhase::AfterLastFile(_) => Self(StopAnswer::Proceed),
        }
    }
}
impl StopFileServicePort for FileDecision {
    type Selection = Remap;
    fn stopped(&mut self, _: &PreparedProgram, _: PlanNodeId) -> StopAnswer {
        self.0
    }
}

#[test]
fn file_loans_use_the_selected_exclusion_and_current_phase() {
    let tree = crate::run_factory::empty_tree();
    let prefix = crate::run_factory::prefix(Off, &tree);
    check(
        &super::super::super::factory::new(
            ExcludedFile {
                file: 17.into(),
                vocabulary: Remap(Function::StartsWith, Function::EndsWith),
            },
            prefix.clone(),
            &Off,
        ),
        17.into(),
        StopAnswer::Empty,
        StopAnswer::Proceed,
    );
    check(
        &super::super::super::factory::new(
            ExcludedFile {
                file: 23.into(),
                vocabulary: Remap(Function::StartsWith, Function::EndsWith),
            },
            prefix,
            &Off,
        ),
        23.into(),
        StopAnswer::Proceed,
        StopAnswer::Empty,
    );
}

fn check(
    service: &impl StopsServicePort<Store, Decision = ExcludedFile, Selection = Remap>,
    excluded: CellWord,
    first: StopAnswer,
    second: StopAnswer,
) {
    assert_eq!(
        service.decision(),
        &ExcludedFile {
            file: excluded,
            vocabulary: Remap(Function::StartsWith, Function::EndsWith),
        }
    );
    let mut work =
        crate::test_operations::workload(OperatorName::Project, 3, Off).expect("project");
    assert_eq!(service.prefix().has_matchers(&work.plan), Presence::Absent);
    let mut buffers = crate::frame_owner::factory::new(
        Store::<false>::default(),
        Off,
        crate::write_policy::factory::new,
    );
    work.input.fail_next_fill = true;
    for (file, closed, expected) in [
        (17, false, first),
        (23, false, second),
        (17, false, first),
        (17, true, StopAnswer::Proceed),
        (23, true, StopAnswer::Proceed),
    ] {
        work.input.file = file.into();
        work.input.closed = closed;
        let mut loan =
            crate::file_loans::new(service, buffers.lend(), &work.input, &mut work.context);
        assert_eq!(loan.stopped(&work.plan, work.node), expected);
    }
    assert!(work.input.fail_next_fill);
}
