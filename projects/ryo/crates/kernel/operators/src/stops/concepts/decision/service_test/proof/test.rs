//! Only an actual stored rowset can satisfy a stored-only proof. A recursive
//! probe can additionally reach through an unpublished intermediate projection.
use super::super::super::service::DecisionService;
use crate::frame_owner::interface::FrameOwnerServicePort as _;
use crate::operator_catalog::types::{OperatorCall, ProjectArguments, UnionArguments};
use crate::prepare::types::{PlanInput, PreparedProgram};
use crate::run::interface::RunServicePort as _;
use crate::stop_file::interface::StopFileServicePort;
use crate::stops::concepts::proof::interface::ProofServicePort;
use crate::stops::types::StopAnswer;
use crate::stops::types::StopAnswer::{Empty, Proceed};
use crate::test_tables::{Store, TestTable};
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::Off;
use ryo_table::table::types::CellWord;

/// The two branches have distinct sources. Emptying the first must stop
/// both projections, but the union needs both branches to be empty.
#[test]
fn recursive_proofs_for_a_stored_empty_producer_expire_after_replacement() {
    let shape = crate::test_dispatch::numeric_shape(1);
    let rows = TestTable::from_rows(&shape, &[&[42]]);
    let empty = TestTable::from_rows(&shape, &[]);
    let project = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec!["0".to_owned().into()],
    });
    let union = OperatorCall::Union(UnionArguments {
        left: 0.into(),
        right: 1.into(),
        extra: Vec::new(),
    });
    let mut work = crate::test_worker::restore_graph(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[
            (
                &OperatorCall::Base(0.into()),
                &[PlanInput::Relation(0.into())],
            ),
            (
                &OperatorCall::Base(1.into()),
                &[PlanInput::Relation(1.into())],
            ),
            (&project, &[PlanInput::Node(0.into())]),
            (&project, &[PlanInput::Node(2.into())]),
            (
                &union,
                &[PlanInput::Node(0.into()), PlanInput::Node(1.into())],
            ),
        ],
        &[shape.clone(), shape],
        vec![rows.clone(), rows.clone()],
        Off,
    )
    .expect("two projections and a union");
    work.input.fail_next_fill = true;
    // The public factory erases the internal proof contract. Keep the native
    // owner here and use the same associated file conversion as production.
    let owner = DecisionService::new(
        crate::run_factory::native_evaluation(&Off),
        crate::stops::concepts::sets::factory::new(Off),
        Off,
    );
    let prefix = crate::run_factory::prefix(Off, &work.input.tree);
    // Verify the public factory on an independent frame so the recursive
    // checks below cannot pre-populate its memo.
    let public = super::super::super::factory::new(
        crate::run_factory::native_evaluation(&Off),
        crate::stops::concepts::sets::factory::new(Off),
        Off,
    );
    let mut projection = crate::frame_owner::factory::new(
        Store::<false>::default(),
        Off,
        crate::write_policy::factory::new,
    );
    for (node, table, first, second, combined) in [
        (0, empty.clone(), Empty, Proceed, Proceed),
        (1, empty.clone(), Empty, Empty, Empty),
        (0, rows, Proceed, Empty, Proceed),
        (0, empty, Empty, Empty, Empty),
    ] {
        projection.seed(node.into(), table.clone());
        {
            let mut file = super::super::borrow_file(
                &public,
                &prefix,
                projection.lend(),
                &work.input,
                &mut work.context,
            );
            check_stops(&mut file, &work.plan, first, second, combined);
        }
        work.worker.seed(node.into(), table);
        {
            let mut loan = super::super::borrow_file(
                &owner,
                &prefix,
                work.worker.frame_owner().lend(),
                &work.input,
                &mut work.context,
            );
            check(
                &mut loan,
                &work.plan,
                work.input.file,
                first,
                second,
                combined,
            );
        }
        let scratch = &work.worker.frame().scratch;
        for (index, expected) in [(2, first), (3, first), (4, combined)] {
            let cached = &scratch.known[index];
            assert_eq!(cached.epoch, scratch.known_epoch);
            assert_eq!(cached.answer, expected);
        }
        assert!(work.input.fail_next_fill);
    }
}

fn check(
    proof: &mut (impl ProofServicePort + StopFileServicePort),
    plan: &PreparedProgram,
    file: CellWord,
    first: StopAnswer,
    second: StopAnswer,
    union: StopAnswer,
) {
    let independent = &plan.as_ref().nodes[1];
    let projected = &plan.as_ref().nodes[2];
    let chained = &plan.as_ref().nodes[3];
    let combined = &plan.as_ref().nodes[4];
    assert_eq!(proof.stored_stop(0.into()), first);
    assert_eq!(proof.stored_stop(1.into()), second);
    assert_eq!(proof.stored_stop(2.into()), Proceed);
    assert_eq!(proof.needs_stored(projected), first);
    assert_eq!(proof.needs_stored(independent), Proceed);
    assert_eq!(proof.needs_stored(chained), Proceed);
    assert_eq!(proof.needs_stored(combined), union);
    assert_eq!(proof.needs_known(plan, projected, file), first);
    assert_eq!(proof.needs_known(plan, independent, file), Proceed);
    assert_eq!(proof.needs_known(plan, chained, file), first);
    assert_eq!(proof.needs_known(plan, combined, file), union);
    assert_eq!(proof.uncached(plan, projected, file), first);
    assert_eq!(proof.uncached(plan, independent, file), Proceed);
    assert_eq!(proof.uncached(plan, chained, file), first);
    assert_eq!(proof.uncached(plan, combined, file), union);
    assert_eq!(proof.known(plan, 2.into(), file), first);
    assert_eq!(proof.known(plan, 1.into(), file), second);
    assert_eq!(proof.known(plan, 3.into(), file), first);
    assert_eq!(proof.known(plan, 4.into(), file), union);
    check_stops(proof, plan, first, second, union);
    // A warm recursive lookup still does not publish the intermediate.
    assert_eq!(proof.known(plan, 3.into(), file), first);
    assert_eq!(proof.stored_stop(2.into()), Proceed);
}

fn check_stops(
    proof: &mut impl StopFileServicePort,
    plan: &PreparedProgram,
    first: StopAnswer,
    second: StopAnswer,
    union: StopAnswer,
) {
    assert_eq!(proof.stopped(plan, 2.into()), first);
    assert_eq!(proof.stopped(plan, 1.into()), second);
    assert_eq!(proof.stopped(plan, 3.into()), first);
    assert_eq!(proof.stopped(plan, 4.into()), union);
}
