//! The `model` service: the implementation of the concept's interface, with no IO and no ports.

use super::interface::Model;
use super::types::KeyTable;
use ryo_language::{Count, Keys as _, KeysService, RetainedKeyIndex};

/// Soft capacity retained in `KeyTable::pending` after early release.
const SOFT_CAP_PENDING: usize = 512;

/// The `model` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ModelService;

impl Model for ModelService {
    fn clear_key_table<Class, Word>(&self, table: &mut KeyTable<Class, Word>) {
        table.classes.clear();
        table.pending.clear();
    }

    fn release_key_index<Class, Word>(&self, table: &mut KeyTable<Class, Word>, soft_cap: Count) {
        if table.classes.capacity() > usize::from(soft_cap) {
            table.index = RetainedKeyIndex::default();
        } else {
            KeysService.clear_keys(&mut table.index);
        }
        table.pending.clear();
        if table.pending.capacity() > SOFT_CAP_PENDING {
            table.pending.shrink_to(SOFT_CAP_PENDING);
        }
    }

    fn release_key_table<Class, Word>(
        &self,
        table: &mut KeyTable<Class, Word>,
        class_cap: Count,
        pending_cap: Count,
    ) {
        let class_limit = usize::from(class_cap);
        let pending_limit = usize::from(pending_cap);
        let oversized = table.classes.capacity() > class_limit;
        table.classes.clear();
        if oversized {
            table.classes.shrink_to(class_limit);
            table.index = RetainedKeyIndex::default();
        } else {
            KeysService.clear_keys(&mut table.index);
        }
        table.pending.clear();
        if table.pending.capacity() > pending_limit {
            table.pending.shrink_to(pending_limit);
        }
    }
}
