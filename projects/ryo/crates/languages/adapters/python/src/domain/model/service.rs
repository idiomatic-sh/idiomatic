//! The `model` service: the implementation of the concept's interface, with no IO and no ports.
use super::interface::{Model, PrepareKeyTable};
use super::types::{KeyTable, KeyTablePreparer, KeyTableState};
use ryo_language::{Count, Instruments, PointName};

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

    type Preparer<'i, I: Instruments + 'i> = KeyTablePreparer<'i, I>;

    fn preparer<'i, I>(&self, instruments: &'i I) -> Self::Preparer<'i, I>
    where
        I: Instruments,
    {
        KeyTablePreparer { instruments }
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

impl<I: Instruments> PrepareKeyTable for KeyTablePreparer<'_, I> {
    fn prepare_key_table<Class, Word>(
        &self,
        table: &mut KeyTable<Class, Word>,
        count: Count,
    ) -> KeyTableState {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(KeyTablePreparer.prepare_key_table)
        )));
        ModelService.clear_key_table(table);
        #[cfg(test)]
        let count = table.reservations.class_count.unwrap_or(count);
        let count = usize::from(count);
        if u32::try_from(count.saturating_sub(1)).is_err()
            || table.classes.try_reserve(count).is_err()
        {
            ModelService.refuse_key_table(table);
        } else {
            table.classes.resize_with(count, || None);
        }
        self.instruments.leave(mark, &[]);
        table.state
    }
}
