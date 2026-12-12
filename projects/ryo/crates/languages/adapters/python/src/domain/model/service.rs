//! The `model` service: the implementation of the concept's interface, with no IO and no ports.

use super::interface::Model;
use super::types::{KeyTable, KeyTableState};
use ryo_language::Count;

/// The `model` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ModelService;

impl Model for ModelService {
    fn reserve_pending<Class, Word>(
        &self,
        table: &mut KeyTable<Class, Word>,
        additional: Count,
    ) -> KeyTableState {
        #[cfg(test)]
        let additional = table.reservations.pending(additional, &table.classes);
        if table.pending.try_reserve(usize::from(additional)).is_err() {
            self.refuse_key_table(table);
        }
        table.state
    }

    fn prepare_key_table<Class, Word>(
        &self,
        table: &mut KeyTable<Class, Word>,
        count: Count,
    ) -> KeyTableState {
        self.clear_key_table(table);
        #[cfg(test)]
        let count = table.reservations.class_count.unwrap_or(count);
        let count = usize::from(count);
        if u32::try_from(count.saturating_sub(1)).is_err()
            || table.classes.try_reserve(count).is_err()
        {
            self.refuse_key_table(table);
        } else {
            table.classes.resize_with(count, || None);
        }
        table.state
    }
    fn refuse_key_table<Class, Word>(&self, table: &mut KeyTable<Class, Word>) {
        self.clear_key_table(table);
        table.state = KeyTableState::Partial;
    }
    fn clear_key_table<Class, Word>(&self, table: &mut KeyTable<Class, Word>) {
        table.state = KeyTableState::Whole;
        table.classes.clear();
        table.pending.clear();
    }
}
