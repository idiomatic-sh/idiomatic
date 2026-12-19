//! Verify independent frames through the selected worker's session contract.
use super::interface::PublicationSessionServicePort as _;
use crate::frame_owner::types::FrameLoan;
use crate::prepare::types::StepScope;
use crate::run::concepts::inputs::schema::StorageTable;
use crate::run::concepts::node_publication::interface::NodePublicationServicePort;
use crate::run::types::{FileBuffers, NodeTable, Publication, StopEpoch};
use crate::test_tables::Store;
use instrumentation::Off;

#[test]
fn a_publication_session_reuses_only_its_own_frame() {
    check(&crate::run_factory::evaluator(Off));
}

fn check<E>(policy: &E)
where
    E: NodePublicationServicePort,
{
    let mut first = FileBuffers::from(Store::<false>::default());
    let mut second = FileBuffers::from(Store::<false>::default());
    let node = 0.into();
    {
        let mut first_session = E::Session::from((policy, FrameLoan(&mut first)));
        let mut second_session = E::Session::from((policy, FrameLoan(&mut second)));
        first_session.install(node, Publication(NodeTable::Empty), StepScope::PerFile);
        second_session.install(node, Publication(NodeTable::Empty), StepScope::CrossFile);
        first_session.install(node, Publication(NodeTable::Absent), StepScope::PerFile);
    }
    assert_eq!(first.scratch.known_epoch, StopEpoch(2));
    assert_eq!(second.scratch.known_epoch, StopEpoch(1));
    assert!(matches!(
        StorageTable::from((&first.scratch, node)).0,
        NodeTable::Absent
    ));
    assert!(matches!(
        StorageTable::from((&second.scratch, node)).0,
        NodeTable::Empty
    ));
}
