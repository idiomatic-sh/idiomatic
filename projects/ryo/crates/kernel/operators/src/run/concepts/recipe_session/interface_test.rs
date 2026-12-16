//! Output accounting and release through the selected worker's borrowed session.
use super::interface::RecipeSessionServicePort as _;
use crate::frame_owner::types::FrameLoan;
use crate::run::concepts::worker_recipe::interface::WorkerRecipeServicePort;
use crate::run::types::{FileBuffers, NodeTable, Publication, TableHandle};
use crate::test_dispatch;
use crate::test_tables::{Store, TestTable};
use instrumentation::Off;

#[test]
fn releasing_temporaries_preserves_tables_below_the_mark() {
    check_release(&crate::run::concepts::worker_recipe::factory::new(
        Off,
        crate::run::concepts::writers::factory::new(Off),
    ));
}

fn check_release<W>(policy: &W)
where
    W: WorkerRecipeServicePort,
{
    let mut buffers = FileBuffers::from(Store::<false>::default());
    let shape = test_dispatch::numeric_shape(1);
    buffers
        .scratch
        .temporaries
        .push(TestTable::from_rows(&shape, &[&[3]]));
    assert_eq!(
        W::Session::from((policy, FrameLoan(&mut buffers)))
            .output_rows(&Publication(NodeTable::Absent)),
        0_usize.into()
    );
    assert_eq!(
        W::Session::from((policy, FrameLoan(&mut buffers)))
            .output_rows(&Publication(NodeTable::Empty)),
        0_usize.into()
    );
    let result = TestTable::from_rows(&shape, &[&[7], &[8]]);
    buffers.scratch.temporaries.push(result.clone());
    assert_eq!(
        usize::from(
            W::Session::from((policy, FrameLoan(&mut buffers))).output_rows(&Publication(
                NodeTable::Materialized(TableHandle::Lent(result))
            ))
        ),
        2
    );
    W::Session::from((policy, FrameLoan(&mut buffers))).release_temporaries(1_usize.into());
    assert_eq!(buffers.scratch.temporaries.len(), 1);
    assert_eq!(buffers.scratch.temporaries[0].rows_as_words(), [[3]]);
}
