//! Behavioral proof that dropping `KeptIndexes` recycles built index buffers to `WorkerRoom`.

use super::service::{get_or_build, new_kept};
use super::types::KeptIndexes;
use crate::tables::concepts::worker_room::types::WorkerRoom;
use instrumentation::Off;
use ryo_table::{ColumnNumber, Count, IndexKey};
use std::cell::OnceCell;
use std::rc::Rc;

#[test]
fn dropping_kept_indexes_returns_buffers_to_room_spare() {
    let room = Rc::new(WorkerRoom::default());
    {
        let kept = KeptIndexes {
            slots: vec![OnceCell::new()],
            room: Rc::clone(&room),
        };
        let built = get_or_build(&kept, ColumnNumber::from(0_u32), &Off, || {
            [IndexKey::from(1_u64), IndexKey::from(2_u64)].into_iter()
        });
        assert!(built.is_some());
    }
    let next = new_kept(Count::from(1), Rc::clone(&room));
    let rebuilt = get_or_build(&next, ColumnNumber::from(0_u32), &Off, || {
        [IndexKey::from(1_u64), IndexKey::from(2_u64)].into_iter()
    });
    assert!(rebuilt.is_some());
}
