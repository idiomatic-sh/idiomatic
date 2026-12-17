//! The `model` service: the implementation of the concept's interface, with no IO and no ports.
use super::interface::ModelServicePort;
use super::types::{KeyTable, KeyTableState};
use ryo_language::Count;
use ryo_language::Instruments;
use ryo_language::PointName;

/// The `model` concept's implementation.
#[derive(Clone, Debug)]
pub(super) struct ModelService<I> {
    /// Records preparation on the selected worker.
    instruments: I,
}
impl<I: Instruments> ModelService<I> {
    /// Retain the caller's instrumentation for all table passes.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> ModelServicePort for ModelService<I> {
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

    fn refuse_key_table<Class, Word>(&self, table: &mut KeyTable<Class, Word>) {
        self.clear_key_table(table);
        table.state = KeyTableState::Partial;
    }
    fn clear_key_table<Class, Word>(&self, table: &mut KeyTable<Class, Word>) {
        table.state = KeyTableState::Whole;
        table.classes.clear();
        table.pending.clear();
    }
    fn prepare_key_table<Class, Word>(
        &self,
        table: &mut KeyTable<Class, Word>,
        count: Count,
    ) -> KeyTableState {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            // Captures retain the original public point name after the policy moved.
            stringify!(KeyTablePreparer),
            stringify!(.),
            stringify!(prepare_key_table)
        )));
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
        self.instruments.leave(mark, &[]);
        table.state
    }
}
