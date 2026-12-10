//! The `model` service: the implementation of the concept's interface, with no IO and no ports.

use super::interface::Model;
use super::types::KeyTable;

/// The `model` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ModelService;

impl Model for ModelService {
    fn clear_key_table<Class, Word>(&self, table: &mut KeyTable<Class, Word>) {
        table.classes.clear();
        table.pending.clear();
    }
}
